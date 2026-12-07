//! Caller witnesses for browsing, staging, preview, publication and closure.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-COMMAND");
mod overlay_support;
use overlay_support::Overlay;
use std::{fs, process::Output};
fn ok(out: Output) -> String {
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}
#[test]
fn document_creation_is_virtual_until_apply_and_drop_is_guarded() {
    let o = Overlay::new("schema=1", &[]);
    let id = "new-doc";
    let doc = "spec://org.fixture/alpha/common/NEW";
    let target = format!("{doc}#FEATURE");
    let dest = o.session_path().with_file_name("NEW.xml");
    ok(o.vibe(&["change", "new", "--id", id, "--title", "New feature"]));
    let dir = o.change_dir().with_file_name(id);
    let stub = o.vibe(&["change", "check", id]);
    assert!(!stub.status.success());
    assert!(String::from_utf8_lossy(&stub.stdout).contains("untouched intent.md scaffold"));
    for name in ["intent.md", "acceptance.md"] {
        fs::write(dir.join(name), "TODO is legitimate prose here.").unwrap();
    }
    let add = [
        "change", "op", "add", "--change", id, "--target", &target, "--parent", doc, "--title",
        "Feature", "--kind", "req", "--key", "Feature", "--pin",
    ];
    assert!(!o.vibe(&add).status.success());
    assert!(!dir.join("delta.toml").exists());
    ok(o.vibe(&[
        "change",
        "op",
        "add-doc",
        "--change",
        id,
        "--target",
        doc,
        "--title",
        "New document",
        "--pin",
    ]));
    ok(o.vibe(&add));
    assert!(
        !o.vibe(&["change", "op", "drop", "--change", id, "op-001"])
            .status
            .success()
    );
    ok(o.vibe(&["change", "op", "drop", "--change", id, "op-002"]));
    assert!(!dir.join("payload/op-002.xml").exists());
    ok(o.vibe(&add));
    ok(o.vibe(&["change", "check", id]));
    ok(o.vibe(&["change", "apply", id, "--plan-only"]));
    let review = ok(o.vibe(&["--json", "change", "review", id]));
    assert!(review.contains("New document"));
    assert!(!dest.exists());
    let selected = vibe_workspace::Workspace::discover_selected(o.root.path()).unwrap();
    let held = vibe_requirements::change::evaluation::evaluate(&selected, id, None, "").unwrap();
    let (added, removed) = held.anchor_delta();
    assert_eq!(added.get(&target).map(String::as_str), Some("op-002"));
    assert!(!added.contains_key(&format!("{doc}#TYPO")) && removed.is_empty());
    let occupied = "<spec xmlns=\"https://vibevm.org/spec/1\"><title>New document</title><OTHER title=\"Unrelated\"/></spec>";
    fs::write(&dest, occupied).unwrap();
    assert!(!o.vibe(&["change", "apply", id]).status.success());
    assert_eq!(fs::read_to_string(&dest).unwrap(), occupied);
    fs::remove_file(&dest).unwrap();
    ok(o.vibe(&["change", "apply", id]));
    assert!(fs::read_to_string(dest).unwrap().contains("FEATURE"));
    ok(o.vibe(&["change", "close", id]));
    assert!(ok(o.vibe(&["change", "list"])).contains("[closed] new-doc"));
    let closed = o.vibe(&["process", "status", "--change", id]);
    assert!(!closed.status.success());
    assert!(
        String::from_utf8_lossy(&closed.stderr).contains("already closed (closure.toml present)")
    );
}
#[test]
fn partial_browsing_diagnoses_malformed_sibling() {
    let o = Overlay::new("schema=1", &[]);
    fs::write(
        o.session_path().with_file_name("BROKEN.xml"),
        "<spec>\n<invalid>\n</spec>\n",
    )
    .unwrap();
    let v: serde_json::Value = serde_json::from_str(&ok(o.vibe(&["units", "--json"]))).unwrap();
    assert!(
        v["units"]
            .as_array()
            .unwrap()
            .iter()
            .any(|u| u["address"].as_str().unwrap().contains("SESSION#"))
    );
    assert!(v["diagnostics"].as_array().unwrap().iter().any(|d| {
        d["file"]
            .as_str()
            .is_some_and(|p| p.ends_with("BROKEN.xml"))
            && d["fix"].is_string()
    }));
    let human = o.vibe(&["units", "--quiet"]);
    assert!(String::from_utf8_lossy(&human.stderr).contains("BROKEN.xml"));
}
#[test]
fn diagnosis_keeps_full_machine_contract_and_listing_never_initializes() {
    let o = Overlay::new("schema=1", &[]);
    let before = o.snapshot();
    assert!(!ok(o.vibe(&["workflow", "diagnose", "--json"])).contains("import_candidates_count"));
    assert!(
        ok(o.vibe(&["workflow", "diagnose", "--compact", "--json"]))
            .contains("import_candidates_count")
    );
    assert!(ok(o.vibe(&["workflow", "diagnose"])).len() <= 5120);
    assert!(ok(o.vibe(&["workflow", "list", "--json"])).contains("\"sessions\":[]"));
    assert_eq!(before, o.snapshot());
}

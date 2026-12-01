mod change_support;
mod common;

use change_support::{ChangeWorld, ID};
use serde_json::Value;
use std::{fs, io::Write as _};

fn rebase_json(w: &ChangeWorld, apply: bool) -> Value {
    let mut args = vec!["--json", "change", "rebase", ID];
    if apply {
        args.push("--apply");
    }
    let out = w.vibe(&args);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-REBASE")]
fn rebase_dry_run_reports_changed_and_writes_nothing() {
    let w = ChangeWorld::installed();
    w.new_change();
    w.upgrade();
    let before = w.snapshot(ID);
    let report = rebase_json(&w, false);
    let origin = &report["origins"][0];
    assert_eq!(report["change_id"], ID);
    assert_eq!(report["applied"], false);
    assert_eq!(origin["pinned"], "feat:org.example/payments@=1.0.0");
    assert_eq!(origin["installed"], "feat:org.example/payments@=1.1.0");
    assert_eq!(origin["manifest"], "changed");
    assert_eq!(origin["documents"][0]["status"], "changed");
    assert_eq!(w.snapshot(ID), before);

    fs::remove_file(w.project.path().join("vibe.lock")).unwrap();
    let missing = rebase_json(&w, false);
    assert!(missing["origins"][0]["installed"].is_null());
    assert_eq!(missing["origins"][0]["documents"][0]["status"], "missing");
    let refused = w.vibe(&["change", "rebase", ID, "--apply"]);
    assert_eq!(refused.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&refused.stderr)
            .contains("no longer resolves in the installed world")
    );
    assert_eq!(w.snapshot(ID), before);
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-REBASE")]
fn rebase_apply_moves_pins_and_keeps_role_documents() {
    let w = ChangeWorld::installed();
    w.new_change();
    w.upgrade();
    let dir = w.change_dir(ID);
    let manifest = dir.join("change.toml");
    fs::OpenOptions::new()
        .append(true)
        .open(&manifest)
        .unwrap()
        .write_all(b"# keep me\n")
        .unwrap();
    let intent = fs::read(dir.join("intent.md")).unwrap();
    let acceptance = fs::read(dir.join("acceptance.md")).unwrap();
    let out = w.vibe(&["change", "rebase", ID, "--apply"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains(&format!("rebased {ID}")));
    let text = fs::read_to_string(manifest).unwrap();
    for line in [
        "package = \"feat:org.example/payments@=1.1.0\"".to_string(),
        "# keep me".into(),
        format!("manifest_sha256 = \"{}\"", w.slot_sha("1.1.0", "vibe.toml")),
        format!(
            "sha256 = \"{}\"",
            w.slot_sha("1.1.0", &common::spec_rel("FEAT-004.md"))
        ),
    ] {
        assert!(text.lines().any(|s| s == line), "missing {line}");
    }
    assert_eq!(fs::read(dir.join("intent.md")).unwrap(), intent);
    assert_eq!(fs::read(dir.join("acceptance.md")).unwrap(), acceptance);
    assert_eq!(
        rebase_json(&w, false)["origins"][0]["documents"][0]["status"],
        "unchanged"
    );
    let after = w.snapshot(ID);
    assert_eq!(rebase_json(&w, true)["applied"], true);
    assert_eq!(w.snapshot(ID), after);
    vibe_requirements::change::read_saved_change(w.project.path(), ".", None, ID).unwrap();
}

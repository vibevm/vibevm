#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#FOLD-LANDING");
mod overlay_support;
use overlay_support::*;
use std::fs;

fn fixture() -> Overlay {
    let o = Overlay::new(
        &format!(
            "schema = 1\n[[operation]]\nid = \"op-1\"\nclass = \"replace\"\ntarget = \"{ADDR}#IDLE-TIMEOUT\"\npayload = \"payload/op-1.xml\"\n"
        ),
        &[("op-1.xml", REPLACE_15)],
    );
    fs::write(
        o.change_dir().join("intent.md"),
        format!("Change `{ADDR}#IDLE-TIMEOUT`.\n"),
    )
    .unwrap();
    fs::write(
        o.change_dir().join("acceptance.md"),
        "### Scenario {#SESSION-ENDS-WHEN-IDLE}\n",
    )
    .unwrap();
    assert!(o.vibe(&["change", "pin", ID]).status.success());
    o
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#FOLD-LANDING")]
fn report_includes_the_requirement_and_its_scenarios() {
    let o = fixture();
    let before = o.snapshot();
    let out = o.vibe(&["--json", "change", "fold", ID, "--plan-only"]);
    assert!(out.status.success(), "{out:?}");
    let plan: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let map = plan["landing_map"].as_array().unwrap();
    assert!(map.iter().all(|e| e["address"].is_string()));
    assert!(map.iter().any(|e| e["item"] == "#SESSION-ENDS-WHEN-IDLE"
        && e["address"] == format!("{ADDR}#SESSION-ENDS-WHEN-IDLE")));
    let text = o.vibe(&["change", "fold", ID, "--plan-only"]);
    assert!(
        String::from_utf8_lossy(&text.stdout)
            .contains("landing #SESSION-ENDS-WHEN-IDLE -> spec://")
    );
    assert_eq!(before, o.snapshot());
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#FOLD-LANDING")]
fn unlanded_declarations_stop_preview_apply_and_close() {
    let o = fixture();
    let acceptance = o.change_dir().join("acceptance.md");
    let missing = format!("{ADDR}#MISSING\n## Requirement {{#SECOND}}\n");
    fs::write(&acceptance, &missing).unwrap();
    let before = o.snapshot();
    for args in [
        vec!["change", "fold", ID, "--plan-only"],
        vec!["change", "fold", ID],
        vec!["change", "check", "--merge-gate"],
    ] {
        let out = o.vibe(&args);
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        if args.len() == 4 || args[1] == "check" {
            let text = String::from_utf8_lossy(&out.stdout);
            assert!(
                text.contains("MISSING") && text.contains("SECOND"),
                "{text}"
            );
        }
    }
    let out = o.vibe(&["--json", "change", "fold", ID, "--plan-only"]);
    let plan: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        plan["landing_map"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["address"].is_null())
            .count(),
        2
    );
    assert_eq!(plan["diagnostics"][0]["code"], "unlanded-item");
    assert_eq!(before, o.snapshot());
    fs::write(&acceptance, "Acceptance").unwrap();
    assert!(o.vibe(&["change", "fold", ID]).status.success());
    fs::write(&acceptance, missing).unwrap();
    assert!(!o.vibe(&["change", "close", ID]).status.success());
    assert!(!o.change_dir().join("closure.toml").exists());
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#MERGE-GATE")]
fn gate_requires_closure_then_treats_contextual_citations_as_history() {
    let o = fixture();
    let gate = || o.vibe(&["change", "check", "--merge-gate"]);
    let open = gate();
    assert_eq!(open.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&open.stdout).contains(ID));
    assert!(!o.vibe(&["change", "close", ID]).status.success());
    assert!(o.vibe(&["change", "fold", ID]).status.success());
    assert!(!gate().status.success());
    assert!(o.vibe(&["change", "close", ID]).status.success());
    let closed = gate();
    assert!(closed.status.success(), "{closed:?}");
    fs::write(o.change_dir().join("intent.md"), format!("{ADDR}#UNMAPPED")).unwrap();
    assert!(gate().status.success());
    fs::remove_file(o.change_dir().join("closure.toml")).unwrap();
    let reopened = gate();
    assert!(!reopened.status.success());
    assert!(String::from_utf8_lossy(&reopened.stdout).contains("UNMAPPED"));
}

#[cfg(unix)]
#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#MERGE-GATE")]
fn hygiene_runs_the_same_gate() {
    let o = fixture();
    let bin = std::path::Path::new(env!("CARGO_BIN_EXE_vibe"))
        .parent()
        .unwrap();
    let path = std::env::join_paths(
        std::iter::once(bin.to_path_buf())
            .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
    )
    .unwrap();
    let run = || {
        std::process::Command::new("python3").arg(concat!(env!("CARGO_MANIFEST_DIR"),"/../../vibevm/vibepacks/org.vibevm.sdd/vibesdd/v1.0.16/skills/vibe-fold/scripts/hygiene_check.py")).arg("--merge-gate").arg(o.root.path()).env("PATH",&path).output().unwrap()
    };
    let open = run();
    assert!(!open.status.success());
    assert!(String::from_utf8_lossy(&open.stdout).contains(ID));
    assert!(o.vibe(&["change", "fold", ID]).status.success());
    assert!(o.vibe(&["change", "close", ID]).status.success());
    let closed = run();
    assert!(closed.status.success(), "{closed:?}");
    fs::write(o.change_dir().join("intent.md"), format!("{ADDR}#MISSING")).unwrap();
    assert!(run().status.success());
    fs::remove_file(o.change_dir().join("closure.toml")).unwrap();
    let missing = run();
    assert!(!missing.status.success());
    assert!(String::from_utf8_lossy(&missing.stdout).contains("MISSING"));
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#MERGE-GATE")]
fn withdrawal_requires_a_reason_and_does_not_certify_an_apply() {
    let o = fixture();
    let abandon = |reason: &str| o.vibe(&["change", "close", ID, "--abandon", reason]);
    assert!(!abandon(" ").status.success());
    assert!(abandon("Superseded by another design").status.success());
    assert!(!o.change_dir().join("closure.toml").exists());
    let gate = || o.vibe(&["change", "check", "--merge-gate"]);
    assert!(gate().status.success());
    fs::write(o.change_dir().join("intent.md"), "Different intent").unwrap();
    assert!(!gate().status.success());
}

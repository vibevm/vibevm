specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-PROCESS");

#[allow(dead_code)] // Only the package initializer is shared with this test.
#[path = "vibesdd_package/support.rs"]
mod support;

use serde_json::{Value, json};
use std::fs;

fn id_states<'a>(rows: &'a Value, field: &str) -> Vec<(&'a str, &'a str)> {
    rows.as_array()
        .unwrap()
        .iter()
        .map(|row| (row["id"].as_str().unwrap(), row[field].as_str().unwrap()))
        .collect()
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-PROCESS")]
fn process_follows_acceptance_role() {
    const ID: &str = "chg-0123456789abcdef0123456789abcdef";
    let (_tmp, user, root, init) = support::init_package(&support::registry());
    assert!(init.status.success(), "init: {init:?}");
    let project: toml::Value =
        toml::from_str(&fs::read_to_string(root.join("vibe.toml")).unwrap()).unwrap();
    assert_eq!(project["project"]["process"].as_str(), Some("vibesdd"));

    let run = |args: &[&str]| {
        let out = user.vibe().current_dir(&root).args(args).output().unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
        out.stdout
    };
    run(&["change", "new", "--title", "First", "--id", ID]);
    let change = root.join("vibevm/vibespecs/changes").join(ID);
    fs::write(change.join("intent.md"), "# Intent\nReturn one receipt.\n").unwrap();
    let acceptance = change.join("acceptance.md");
    fs::write(&acceptance, "# Acceptance\nOne receipt is returned.\n").unwrap();

    let check_status = |acceptance_file: &str| {
        let report: Value =
            serde_json::from_slice(&run(&["--json", "process", "status", "--change", ID])).unwrap();
        assert_eq!(report["process"], "vibesdd");
        assert_eq!(report["protocol"], "vibe-process-status/2");
        let artifacts = &report["artifacts"];
        assert_eq!(
            id_states(artifacts, "state"),
            [
                ("intent", "done"),
                ("acceptance", "done"),
                ("delta", "ready"),
                ("work", "ready")
            ]
        );
        assert_eq!(artifacts[1]["files"], json!([acceptance_file]));
        assert_eq!(artifacts[3]["files"], json!([]));
        assert_eq!(
            id_states(&report["gates"], "status"),
            [
                ("no-open-questions", "not-applicable"),
                ("non-empty-artifact", "satisfied"),
                ("pins-fresh", "not-applicable")
            ]
        );
    };
    check_status("acceptance.md");

    fs::rename(acceptance, change.join("criteria.md")).unwrap();
    let manifest = change.join("change.toml");
    let mut doc: toml::Value = toml::from_str(&fs::read_to_string(&manifest).unwrap()).unwrap();
    let row = doc["documents"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|row| row["role"].as_str() == Some("acceptance"))
        .unwrap();
    row["path"] = "criteria.md".into();
    fs::write(manifest, toml::to_string(&doc).unwrap()).unwrap();
    check_status("criteria.md");
}

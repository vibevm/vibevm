mod common;

use serde_json::{Value, json};
use std::{fs, path::Path};
use tempfile::TempDir;

fn write_project(root: &Path) {
    fs::write(
        root.join("vibe.toml"),
        "[project]\nname = \"lane-state\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    fs::create_dir_all(root.join(common::boot_dir())).unwrap();
    fs::write(
        root.join(common::static_md_rel()),
        "<!-- vibe:static org.x/a — a.md -->\nbody\n",
    )
    .unwrap();
    fs::write(root.join(common::index_rel()), "schema = 1\n").unwrap();
}

fn run_tree_json(root: &Path) -> Value {
    let output = vibe_test_support::vibe()
        .args(["tree", "--json", "--path"])
        .arg(root)
        .assert()
        .success();
    serde_json::from_slice(&output.get_output().stdout).unwrap()
}

fn assert_schema_valid(mut doc: Value) {
    let map = doc.as_object_mut().unwrap();
    for key in ["ok", "command", "invoked_by", "unattended"] {
        map.remove(key);
    }
    let schema: Value =
        serde_json::from_str(include_str!("../resources/package-tree.schema.v1.json")).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let errors: Vec<_> = validator
        .iter_errors(&doc)
        .map(|err| format!("{} @ {}", err, err.instance_path()))
        .collect();
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

#[test]
fn tree_json_reports_unreadable_boot_lanes_with_their_error() {
    let project = TempDir::new().unwrap();
    let root = project.path();
    write_project(root);
    let intact = run_tree_json(root);
    for name in ["static_md", "index_md"] {
        let lane = &intact["boot"][name];
        assert_eq!(lane["state"], "present");
        assert_eq!(lane["present"], true);
        assert!(lane.get("error").is_none());
    }

    let static_path = root.join(common::static_md_rel());
    let index_path = root.join(common::index_rel());
    fs::write(&static_path, [0xff, 0xfe]).unwrap();
    fs::write(&index_path, [0xff]).unwrap();
    let unreadable = run_tree_json(root);
    for name in ["static_md", "index_md"] {
        let lane = &unreadable["boot"][name];
        assert_eq!(lane["state"], "unreadable");
        assert_eq!(lane["present"], false);
        assert!(lane["error"].as_str().unwrap().contains("UTF-8"));
    }
    let static_lane = &unreadable["boot"]["static_md"];
    assert_eq!(static_lane["bytes"], 0);
    assert_eq!(static_lane["lines"], 0);
    assert_eq!(static_lane["contributions"], json!([]));
    assert_eq!(unreadable["boot"]["index_md"]["entries"], json!([]));
    assert_schema_valid(unreadable);

    fs::remove_file(index_path).unwrap();
    fs::remove_file(static_path).unwrap();
    let absent = run_tree_json(root);
    assert_eq!(absent["boot"]["static_md"], Value::Null);
    assert_eq!(absent["boot"]["index_md"]["state"], "absent");
    assert!(absent["boot"]["index_md"].get("error").is_none());
}

#[cfg(unix)]
#[test]
fn tree_json_reports_unreadable_boot_lanes_on_permission_denied() {
    use std::os::unix::fs::PermissionsExt;
    let project = TempDir::new().unwrap();
    let root = project.path();
    write_project(root);
    let path = root.join(common::static_md_rel());
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(&path).is_ok() {
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        eprintln!("skipping permission denial: process can read mode 000");
        return;
    }
    let doc = run_tree_json(root);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(doc["boot"]["static_md"]["state"], "unreadable");
    assert!(
        doc["boot"]["static_md"]["error"]
            .as_str()
            .unwrap()
            .contains("Permission denied")
    );
}

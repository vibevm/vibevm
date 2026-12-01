mod change_support;
mod common;

use change_support::{ADDRESS, ChangeWorld, ID};
use std::fs;

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-SCAFFOLD")]
fn new_from_installed_origin_writes_a_valid_change() {
    let w = ChangeWorld::installed();
    w.new_change();
    let dir = w.change_dir(ID);
    assert_eq!(
        fs::read_to_string(dir.join("intent.md")).unwrap(),
        format!(
            "# EU payouts\n\nOrigin: {ADDRESS} (feat:org.example/payments@=1.0.0)\n\nDescribe the intended change here.\n"
        )
    );
    assert_eq!(
        fs::read_to_string(dir.join("acceptance.md")).unwrap(),
        "# Acceptance: EU payouts\n\n- [ ] Describe how a reviewer confirms the change.\n"
    );
    let text = fs::read_to_string(dir.join("change.toml")).unwrap();
    for line in [
        "package = \"feat:org.example/payments@=1.0.0\"".to_string(),
        "slug = \"eu-payouts\"".to_string(),
        format!("manifest_sha256 = \"{}\"", w.slot_sha("1.0.0", "vibe.toml")),
        format!(
            "sha256 = \"{}\"",
            w.slot_sha("1.0.0", &common::spec_rel("FEAT-004.md"))
        ),
    ] {
        assert!(text.lines().any(|s| s == line), "missing {line}");
    }
    vibe_requirements::change::read_saved_change(w.project.path(), ".", None, ID).unwrap();
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-SCAFFOLD")]
fn new_refuses_an_existing_change_directory() {
    let w = ChangeWorld::installed();
    w.new_change();
    fs::write(w.change_dir(ID).join("intent.md"), "hand-edited intent\n").unwrap();
    let before = w.snapshot(ID);
    let out = w.vibe(&[
        "change",
        "new",
        "--from",
        ADDRESS,
        "--title",
        "EU payouts",
        "--id",
        ID,
    ]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("already exists"));
    assert_eq!(w.snapshot(ID), before);
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-SCAFFOLD")]
fn new_generates_a_chg_id_and_reports_json() {
    let w = ChangeWorld::installed();
    let out = w.vibe(&[
        "--json",
        "change",
        "new",
        "--from",
        ADDRESS,
        "--title",
        "EU payouts",
    ]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let doc: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let id = doc["change_id"].as_str().unwrap();
    let hex = id.strip_prefix("chg-").unwrap();
    assert_eq!(hex.len(), 32);
    assert!(
        hex.bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    );
    assert!(w.change_dir(id).is_dir());
    assert_eq!(
        w.project.path().join(doc["directory"].as_str().unwrap()),
        w.change_dir(id)
    );
    assert_eq!(
        doc["files"],
        serde_json::json!(["intent.md", "acceptance.md", "change.toml"])
    );
}

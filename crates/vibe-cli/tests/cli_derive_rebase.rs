#[path = "cli_derive/support.rs"]
#[allow(dead_code, reason = "each derive test binary uses part of the fixture")]
mod support;

use serde_json::json;
use sha2::{Digest, Sha256};
use std::fs;
use support::Fixture;

#[test]
fn derive_rebase_takes_upstream_only_where_unedited() {
    let f = Fixture::installed();
    f.json(&["derive", "org.fixture/style:templates", "--to", "local/t"]);
    f.publish(
        "1.1.0",
        &[
            ("templates/a.txt", b"alpha up\n"),
            ("templates/b.txt", b"beta two\n"),
            ("templates/img.bin", &[0, 159, 146, 150]),
        ],
    );
    f.upgrade_to("1.1.0");
    fs::write(f.file("local/t/a.txt"), b"alpha local\n").unwrap();
    let record_path = f.file("vibe-derive.toml");
    let before = fs::read(&record_path).unwrap();
    let mut args = vec!["derive", "rebase", "style-templates"];
    let preview = f.json(&args);
    assert_eq!(
        preview,
        json!({"ok":true,"command":"derive rebase","name":"style-templates","from_version":"1.0.0","to_version":"1.1.0","applied":false,"updates":["b.txt"],"conflicts":["a.txt"]})
    );
    assert_eq!(fs::read(f.file("local/t/b.txt")).unwrap(), b"beta\n");
    assert_eq!(fs::read(&record_path).unwrap(), before);
    args.push("--accept");
    let refused = f.fail(&args);
    assert!(String::from_utf8_lossy(&refused.stderr).contains("has conflicts in a.txt"));
    assert_eq!(fs::read(f.file("local/t/b.txt")).unwrap(), b"beta\n");
    assert_eq!(fs::read(&record_path).unwrap(), before);
    assert_eq!(f.records()["copy"][0]["version"].as_str(), Some("1.0.0"));
    args.push("--keep-local");
    assert_eq!(f.json(&args)["applied"], true);
    assert_eq!(fs::read(f.file("local/t/b.txt")).unwrap(), b"beta two\n");
    assert_eq!(fs::read(f.file("local/t/a.txt")).unwrap(), b"alpha local\n");
    let records = f.records();
    let copy = &records["copy"][0];
    assert_eq!(copy["version"].as_str(), Some("1.1.0"));
    let a = copy["file"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["path"].as_str() == Some("a.txt"))
        .unwrap();
    assert_eq!(
        a["sha256"].as_str().unwrap(),
        format!("{:x}", Sha256::digest(b"alpha up\n"))
    );
    let show = f.json(&["derive", "show", "style-templates"]);
    assert_eq!(
        show["files"][0],
        json!({"path":"a.txt","status":"modified"})
    );
    assert_eq!(
        show["files"][1],
        json!({"path":"b.txt","status":"unchanged"})
    );
}

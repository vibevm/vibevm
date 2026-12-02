#[path = "cli_derive/support.rs"]
#[allow(dead_code, reason = "each derive test binary uses part of the fixture")]
mod support;

use serde_json::json;
use std::fs;
use support::Fixture;

#[test]
fn derive_remove_keeps_edited_bytes() {
    let f = Fixture::installed();
    let name = "style-templates";
    let source = "org.fixture/style:templates";
    f.json(&["derive", source, "--to", "local/t"]);
    fs::write(f.file("local/t/a.txt"), b"alpha edited\n").unwrap();
    let record_path = f.file("vibe-derive.toml");
    let before = fs::read(&record_path).unwrap();
    let refusal = f.fail(&["derive", "remove", name]);
    assert!(
        String::from_utf8_lossy(&refusal.stderr)
            .contains("has edited files (a.txt); nothing was removed")
    );
    assert_eq!(fs::read(f.file("local/t/b.txt")).unwrap(), b"beta\n");
    assert_eq!(fs::read(&record_path).unwrap(), before);
    assert_eq!(f.records()["copy"].as_array().unwrap().len(), 1);

    let out = f.json(&["derive", "remove", name, "--force"]);
    assert_eq!(
        out,
        json!({"ok":true, "command":"derive remove", "name":name, "removed":["b.txt", "img.bin"], "kept":["a.txt"]})
    );
    assert_eq!(
        fs::read(f.file("local/t/a.txt")).unwrap(),
        b"alpha edited\n"
    );
    assert!(!f.file("local/t/b.txt").exists());
    assert!(!f.file("local/t/img.bin").exists());
    assert_eq!(f.records().get("copy"), None);
    assert_eq!(f.records()["schema"].as_integer(), Some(1));

    f.json(&["derive", source, "--to", "local/u"]);
    f.json(&["derive", "remove", name]);
    assert!(!f.file("local/u").exists());
    assert_eq!(
        fs::read(f.file("local/t/a.txt")).unwrap(),
        b"alpha edited\n"
    );
}

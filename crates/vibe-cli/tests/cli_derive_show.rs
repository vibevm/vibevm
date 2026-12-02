#[path = "cli_derive/support.rs"]
#[allow(dead_code, reason = "each derive test binary uses part of the fixture")]
mod support;

use serde_json::json;
use std::fs;
use support::Fixture;

#[test]
fn derive_show_reports_local_edits() {
    let f = Fixture::installed();
    assert_eq!(f.json(&["derive", "list"])["copies"], json!([]));
    f.json(&["derive", "org.fixture/style:templates", "--to", "local/t"]);
    fs::write(f.file("local/t/a.txt"), b"alpha edited\n").unwrap();
    fs::remove_file(f.file("local/t/b.txt")).unwrap();
    fs::write(f.file("local/t/new.txt"), b"new\n").unwrap();
    fs::remove_file(f.file("vibe.lock")).unwrap();
    let show = f.json(&["derive", "show", "style-templates"]);
    assert_eq!(
        show["files"],
        json!([
            {"path":"a.txt","status":"modified"}, {"path":"b.txt","status":"deleted"},
            {"path":"img.bin","status":"unchanged"}, {"path":"new.txt","status":"added"}
        ])
    );
    let list = f.json(&["derive", "list"]);
    assert_eq!(
        list["copies"],
        json!([{"name":"style-templates","package":"org.fixture/style","version":"1.0.0","path":"templates","to":"local/t","changed":3}])
    );
    let err = f.fail(&["derive", "show", "nope"]);
    assert!(String::from_utf8_lossy(&err.stderr).contains("no derived copy named `nope`"));
}

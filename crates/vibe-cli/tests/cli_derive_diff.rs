#[path = "cli_derive/support.rs"]
#[allow(dead_code, reason = "each derive test binary uses part of the fixture")]
mod support;

use serde_json::json;
use std::fs;
use support::Fixture;

#[test]
fn derive_diff_separates_upstream_and_local_changes() {
    let f = Fixture::installed();
    f.json(&["derive", "org.fixture/style:templates", "--to", "local/t"]);
    fs::write(f.file("local/t/a.txt"), b"alpha local\n").unwrap();
    f.publish(
        "1.1.0",
        &[
            ("templates/a.txt", b"alpha\n"),
            ("templates/b.txt", b"beta two\n"),
            ("templates/img.bin", &[0, 159, 146, 150]),
            ("templates/c.txt", b"gamma\n"),
        ],
    );
    f.upgrade_to("1.1.0");
    let before = fs::read(f.file("vibe-derive.toml")).unwrap();
    let diff = || f.json(&["derive", "diff", "style-templates"]);
    let doc = diff();
    assert_eq!(doc["base_version"], "1.0.0");
    assert_eq!(doc["upstream_version"], "1.1.0");
    assert_eq!(
        doc["files"],
        json!([
            {"path":"a.txt","status":"local-changed","text":true,"diff":"-alpha local\n+alpha\n"},
            {"path":"b.txt","status":"upstream-changed","text":true,"diff":"-beta\n+beta two\n"},
            {"path":"c.txt","status":"upstream-added","text":true,"diff":"+gamma\n"},
            {"path":"img.bin","status":"same","text":false,"diff":null}
        ])
    );
    fs::write(f.file("local/t/b.txt"), b"beta local\n").unwrap();
    assert_eq!(diff()["files"][1]["status"], "both-changed");
    fs::write(f.file("local/t/b.txt"), b"beta two\n").unwrap();
    assert_eq!(diff()["files"][1]["status"], "same");
    assert_eq!(fs::read(f.file("vibe-derive.toml")).unwrap(), before);
}

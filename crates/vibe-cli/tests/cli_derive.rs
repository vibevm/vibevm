#[path = "cli_derive/support.rs"]
#[allow(dead_code, reason = "each derive test binary uses part of the fixture")]
mod support;

use sha2::{Digest, Sha256};
use std::fs;
use support::{Fixture, V1};

#[test]
fn derive_copies_a_tree_and_records_it() {
    let f = Fixture::installed();
    let tree = ["derive", "org.fixture/style:templates", "--to", "local/t"];
    let doc = f.json(&tree);
    assert_eq!(doc["name"], "style-templates");
    assert_eq!(
        doc["files"],
        serde_json::json!(["a.txt", "b.txt", "img.bin"])
    );
    for (path, bytes) in V1 {
        let rel = path.strip_prefix("templates/").unwrap();
        assert_eq!(&fs::read(f.file("local/t").join(rel)).unwrap(), bytes);
    }
    let single = f.json(&[
        "derive",
        "org.fixture/style:templates/a.txt",
        "--to",
        "local/one",
    ]);
    assert_eq!(single["name"], "style-a-txt");
    assert_eq!(fs::read(f.file("local/one/a.txt")).unwrap(), b"alpha\n");
    let records = f.records();
    let copies = records["copy"].as_array().unwrap();
    assert_eq!(copies.len(), 2);
    let copy = copies
        .iter()
        .find(|c| c["name"].as_str() == Some("style-templates"))
        .unwrap();
    assert_eq!(copy["version"].as_str(), Some("1.0.0"));
    let files = copy["file"].as_array().unwrap();
    assert_eq!(files.len(), V1.len());
    for (row, (path, bytes)) in files.iter().zip(V1) {
        assert_eq!(row["path"].as_str(), path.strip_prefix("templates/"));
        assert_eq!(
            row["sha256"].as_str().unwrap(),
            format!("{:x}", Sha256::digest(bytes))
        );
    }
    let before = fs::read(f.file("vibe-derive.toml")).unwrap();
    f.fail(&tree);
    f.fail(&[
        "derive",
        "org.fixture/style:templates",
        "--to",
        "../outside",
    ]);
    f.fail(&["derive", "org.fixture/style:missing", "--to", "local/u"]);
    assert_eq!(fs::read(f.file("vibe-derive.toml")).unwrap(), before);
    assert_eq!(fs::read(f.file("local/t/a.txt")).unwrap(), b"alpha\n");
    assert!(!f.file("local/u").exists());
}

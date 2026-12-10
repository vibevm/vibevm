//! Real SQLite snapshots and filesystem ownership boundaries.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use jsonslug::{CollectionSpec, ProjectionStatus as S, Store};
use serde_json::{Value, json};
use std::fs;
use tempfile::TempDir;
fn setup() -> (TempDir, Store) {
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    let dir = builder.tempdir().unwrap();
    let mut db = Store::open(&dir.path().join("private/store.db")).unwrap();
    db.write_json(
        br#"{"c":{"k":42},"title":"draft"}"#,
        &[CollectionSpec {
            name: "c".into(),
            index_paths: vec![],
            fts_paths: vec![],
        }],
        None,
    )
    .unwrap();
    (dir, db)
}
#[test]
fn jsl2_projection_across_processes() {
    const PATH_VAR: &str = "JSONSLUG_JSL2_CHILD_DB";
    if let Some(path) = std::env::var_os(PATH_VAR) {
        let mut db = Store::open(std::path::Path::new(&path)).unwrap();
        db.write_json(b"{\"n\":50}", &[], Some(49)).unwrap();
        assert_eq!(db.project(50, "view.json", false).1, S::Published);
        return;
    }
    let (dir, mut db) = setup();
    for n in 2..=49 {
        db.write_json(format!("{{\"n\":{n}}}").as_bytes(), &[], Some(n - 1))
            .unwrap();
    }
    let path = dir.path().join("private/store.db");
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "jsl2_projection_across_processes"])
        .env(PATH_VAR, &path)
        .output()
        .unwrap();
    assert!(
        child.status.success(),
        "{}",
        String::from_utf8_lossy(&child.stderr)
    );
    assert_eq!(db.project(49, "view.json", true).1, S::Stale);
    let v: Value =
        serde_json::from_slice(&fs::read(path.with_file_name("view.json")).unwrap()).unwrap();
    assert_eq!(v["_projection"]["revision"], 50);
}
#[test]
fn jsl2_projection_ownership() {
    let (dir, mut db) = setup();
    let shadow = dir.path().join("private/view.json");
    fs::write(&shadow, b"legacy").unwrap();
    assert_eq!(db.project(1, "view.json", false), (1, S::Conflict));
    assert_eq!(fs::read(&shadow).unwrap(), b"legacy");
    assert_eq!(db.project(1, "view.json", true), (1, S::Published));
    let v: Value = serde_json::from_slice(&fs::read(&shadow).unwrap()).unwrap();
    assert_eq!(
        v,
        json!({"c":{"k":42},"title":"draft","_projection":{"source":"store.db","engine":"jsonslug","revision":1,"read_only":true}})
    );
    assert!(db.document().unwrap().get("_projection").is_none());
    assert_eq!(db.project(1, "view.json", false).1, S::Published);
    fs::write(&shadow, b"modified").unwrap();
    assert_eq!(db.project(1, "view.json", false).1, S::Conflict);
    assert_eq!(fs::read(&shadow).unwrap(), b"modified");
    assert_eq!(db.project(1, "view.json", true).1, S::Published);
    assert_eq!(db.revision().unwrap(), 1);
}
#[test]
fn jsl2_projection_path_and_failure() {
    let (dir, mut db) = setup();
    let own = dir.path().join("private");
    let outside = dir.path().join("foreign.json");
    fs::write(&outside, b"keep").unwrap();
    let c = rusqlite::Connection::open(own.join("store.db")).unwrap();
    c.execute(
        "INSERT INTO _meta VALUES('projection_name',?)",
        [outside.to_str().unwrap()],
    )
    .unwrap();
    assert_eq!(db.project(1, "view.json", true).1, S::Published);
    for n in [
        "../foreign.json",
        "a/b.json",
        "store.db",
        "store.db-wal",
        "store.db-shm",
        "store.db-journal",
        "server.lock",
    ] {
        assert_eq!(db.project(1, n, true).1, S::InvalidDestination)
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&outside, own.join("link.json")).unwrap();
        assert_eq!(db.project(1, "link.json", true).1, S::Failed)
    }
    assert_eq!(fs::read(outside).unwrap(), b"keep");
    fs::create_dir(own.join("blocked.json")).unwrap();
    assert_eq!(db.project(1, "blocked.json", true), (1, S::Failed));
    drop(db);
    let db = Store::open(&own.join("store.db")).unwrap();
    assert_eq!(db.revision().unwrap(), 1);
    assert_eq!(db.document().unwrap()["c"]["k"], 42);
}

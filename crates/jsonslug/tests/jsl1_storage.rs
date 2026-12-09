//! Inspect committed SQLite state from a second connection, not just the API result.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use jsonslug::{CollectionSpec, JournalCapability, JsonslugError, Store};
use rusqlite::{Connection, ffi};
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
};
fn location() -> (tempfile::TempDir, PathBuf) {
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    let d = builder.tempdir().unwrap();
    let p = d.path().join("private/store.db");
    (d, p)
}
fn spec() -> [CollectionSpec; 1] {
    [CollectionSpec {
        name: "tasks".into(),
        index_paths: ["missing", "done", "open", "rank", "title"]
            .map(str::to_string)
            .to_vec(),
        fts_paths: vec!["title".into()],
    }]
}
fn doc() -> serde_json::Value {
    json!({"header":"old", "tasks":{"one":{"done":false,"open":true,"rank":42,"title":"pear"}}})
}
fn text(c: &Connection, q: &str) -> String {
    c.query_row(q, [], |r| r.get(0)).unwrap()
}
#[test]
fn jsl1_runtime_and_typed_index() {
    let (_dir, p) = location();
    let mut s = Store::open(&p).unwrap();
    assert_eq!(s.effective_journal_mode(), "wal");
    s.write_json(doc().to_string().as_bytes(), &spec(), Some(0))
        .unwrap();
    let c = Connection::open(p).unwrap();
    assert_eq!(text(&c, "SELECT sqlite_version()"), "3.53.2");
    assert_eq!(text(&c, "SELECT typeof(jsonb('{}'))"), "blob");
    assert_eq!(
        text(
            &c,
            "SELECT json_extract(_items.doc,'$.title') FROM _items JOIN _fts ON _fts.rowid=_items.id WHERE _fts MATCH 'pear'"
        ),
        "pear"
    );
    assert_eq!(
        text(
            &c,
            "SELECT group_concat(kind||':'||typeof(v),',' ORDER BY kind) FROM _idx"
        ),
        "0:integer,1:integer,2:integer,3:integer,4:text"
    );
    assert_eq!(s.document().unwrap(), doc());
}
#[test]
fn jsl1_journal_negotiation() {
    let (_dir, p) = location();
    drop(Store::open(&p).unwrap());
    for code in [
        ffi::SQLITE_BUSY,
        ffi::SQLITE_LOCKED,
        ffi::SQLITE_PERM,
        ffi::SQLITE_CORRUPT,
        ffi::SQLITE_IOERR_SHMOPEN,
    ] {
        let res = Store::open_with_capability(&p, || {
            Err(rusqlite::Error::SqliteFailure(ffi::Error::new(code), None).into())
        });
        assert!(matches!(res, Err(JsonslugError::Sql(_))));
        assert_eq!(
            text(&Connection::open(&p).unwrap(), "PRAGMA journal_mode"),
            "wal"
        );
    }
    let s =
        Store::open_with_capability(&p, || Ok(JournalCapability::SharedMemoryUnsupported)).unwrap();
    assert_eq!(s.effective_journal_mode(), "delete");
    assert_eq!(
        text(&Connection::open(&p).unwrap(), "PRAGMA journal_mode"),
        "delete"
    );
}
#[test]
fn jsl1_cas_noop_and_full_width() {
    let (_dir, p) = location();
    let mut s = Store::open(&p).unwrap();
    let c = Connection::open(&p).unwrap();
    let bytes = doc().to_string();
    let bytes = bytes.as_bytes();
    c.execute(
        "UPDATE _meta SET val=? WHERE key='revision'",
        [(u64::MAX - 1).to_string()],
    )
    .unwrap();
    assert_eq!(
        s.write_json(bytes, &spec(), Some(u64::MAX - 1))
            .unwrap()
            .revision,
        u64::MAX
    );
    assert_eq!(text(&c, "SELECT hex(rev) FROM _items"), "FFFFFFFFFFFFFFFF");
    assert!(
        !s.write_json(bytes, &spec(), Some(u64::MAX))
            .unwrap()
            .changed
    );
    assert!(matches!(
        s.write_json(bytes, &spec(), Some(0)),
        Err(JsonslugError::Conflict { .. })
    ));
    assert!(matches!(
        s.write_json(b"{}", &[], Some(u64::MAX)),
        Err(JsonslugError::Overflow)
    ));
    assert_eq!(s.document().unwrap(), doc());
}
#[test]
fn jsl1_rollback_all_tables() {
    let (_dir, p) = location();
    let mut s = Store::open(&p).unwrap();
    s.write_json(doc().to_string().as_bytes(), &spec(), None)
        .unwrap();
    let c = Connection::open(&p).unwrap();
    c.execute_batch("CREATE TRIGGER reject_revision BEFORE UPDATE ON _meta WHEN NEW.key='revision' BEGIN SELECT RAISE(ABORT,'witness: fail at end of write'); END").unwrap();
    let next = json!({"header":"new","tasks":{"two":{"title":"apple","rank":99}}});
    assert!(
        s.write_json(next.to_string().as_bytes(), &spec(), Some(1))
            .is_err()
    );
    assert_eq!(s.document().unwrap(), doc());
    assert_eq!(s.revision().unwrap(), 1);
    assert_eq!(
        text(&c, "SELECT item_key||':'||v FROM _idx WHERE kind=3"),
        "one:42"
    );
    assert_eq!(text(&c, "SELECT group_concat(body) FROM _fts"), "pear");
}
#[test]
fn jsl1_foreign_and_future_untouched() {
    for (future, capability) in [true, false].into_iter().flat_map(|f| {
        [
            JournalCapability::Probe,
            JournalCapability::SharedMemoryUnsupported,
        ]
        .map(|mode| (f, mode))
    }) {
        let (_dir, p) = location();
        drop(Store::open_with_capability(&p, || Ok(capability)).unwrap());
        let c = Connection::open(&p).unwrap();
        if future {
            c.execute("UPDATE _meta SET val='2' WHERE key='schema_version'", [])
                .unwrap();
        } else {
            c.execute("DROP TABLE _meta", []).unwrap();
        }
        drop(c);
        let bytes = fs::read(&p).unwrap();
        assert!(matches!(Store::open(&p), Err(JsonslugError::Schema)));
        assert_eq!(fs::read(&p).unwrap(), bytes);
        assert_eq!(fs::read_dir(p.parent().unwrap()).unwrap().count(), 1);
    }
}
#[test]
fn jsl1_import_strict_and_once() {
    let (dir, p) = location();
    let mut s = Store::open(&p).unwrap();
    let src = dir.path().join("source");
    for bad in [
        r#"{"tasks":{"a":[{"k":1,"k":2}]}}"#,
        r#"{"_projection":{},"tasks":{}}"#,
    ] {
        fs::write(&src, bad).unwrap();
        assert!(s.import_json(&src, &spec()).is_err());
        assert_eq!(fs::read_to_string(&src).unwrap(), bad);
        assert_eq!(s.revision().unwrap(), 0);
    }
    fs::write(&src, doc().to_string()).unwrap();
    assert!(s.import_json(&src, &spec()).unwrap().changed);
    fs::remove_file(src).unwrap();
    drop(s);
    let mut s = Store::open(&p).unwrap();
    assert!(
        !s.import_json(&dir.path().join("gone"), &spec())
            .unwrap()
            .changed
    );
    assert_eq!(s.document().unwrap(), doc());
}
#[cfg(unix)]
#[test]
fn jsl1_nofollow_and_modes() {
    use std::os::unix::fs::{MetadataExt, symlink};
    let (dir, p) = location();
    drop(Store::open(&p).unwrap());
    assert_eq!(fs::metadata(&p).unwrap().mode() & 0o777, 0o600);
    assert_eq!(
        fs::metadata(p.parent().unwrap()).unwrap().mode() & 0o777,
        0o700
    );
    let link = dir.path().join("linked");
    symlink(p.parent().unwrap(), &link).unwrap();
    assert!(Store::open(&link.join("file")).is_err());
    let leaf = p.with_file_name("leaf");
    symlink(&p, &leaf).unwrap();
    assert!(Store::open(&leaf).is_err());
    assert!(jsonslug::replace_private(&leaf, b"bad").is_err());
    for suffix in ["wal", "shm", "journal"] {
        let side = p.with_file_name(format!("store.db-{suffix}"));
        symlink(dir.path().join("absent"), &side).unwrap();
        assert!(Store::open(&p).is_err());
        fs::remove_file(side).unwrap();
    }
    for bad in [
        Path::new(":memory:"),
        Path::new("file:foo"),
        &p.with_file_name("NUL.db"),
        &dir.path().join("private/../unsafe.db"),
    ] {
        assert!(Store::open(bad).is_err());
    }
}

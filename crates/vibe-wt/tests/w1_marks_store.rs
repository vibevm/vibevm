#![deny(unsafe_code)]
use std::{fs, path::Path, process::Command};
use tempfile::tempdir;
use vibe_wt::{WtEnv, WtError, marks::*};

fn git_doc(path: &str) -> DocKey {
    DocKey::Git {
        place_id: "main".into(),
        rel_path: path.into(),
    }
}

fn standalone(path: &Path) -> DocKey {
    DocKey::Standalone {
        canonical_path: path.canonicalize().unwrap().to_str().unwrap().into(),
    }
}

fn mark(doc: DocKey) -> StoredMarkRecord {
    StoredMarkRecord {
        id: MarkId::generate().unwrap(),
        doc,
        kind: StoredMarkKind::Bookmark,
        fingerprint: AnchorFingerprint {
            line_hint: 3,
            col_hint: 4,
            line_hash: u64::MAX,
            before_hash: 2,
            after_hash: 5,
            struct_path: String::new(),
            file_sha256: [0xab; 32],
            git_blob: None,
            snippet: Some("private fragment".into()),
            bias: AnchorBias::Left,
            end_bias: None,
            range_len: 0,
        },
        note: Some("review".into()),
        updated_epoch_ms: 123,
    }
}

#[test]
fn fresh_git_preview_creates_nothing_then_marks_survive_reload() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    assert!(
        Command::new("git")
            .args(["init", "-q"])
            .current_dir(root)
            .status()
            .unwrap()
            .success()
    );
    let common = root.join(".git");
    let mut a = mark(git_doc("a.txt"));
    let store =
        PersistentMarkStore::discover_for_path(&root.join("a.txt"), &WtEnv::empty()).unwrap();
    assert!(store.list(&a.doc).unwrap().is_empty());
    assert!(store.list_all().unwrap().is_empty());
    assert_eq!(store.get(&a.id).unwrap(), None);
    assert!(!common.join("vwt").exists());
    let b = mark(DocKey::Git {
        place_id: "linked".into(),
        rel_path: "a.txt".into(),
    });
    store.put(a.clone()).unwrap();
    store.put(b.clone()).unwrap();
    a.kind = StoredMarkKind::ReviewNote;
    store.put(a.clone()).unwrap();
    assert_eq!(store.list(&a.doc).unwrap(), [a.clone()]);
    a.fingerprint.range_len = 8;
    a.fingerprint.end_bias = Some(AnchorBias::Right);
    assert!(
        store
            .update_fingerprint(&a.id, a.fingerprint.clone())
            .unwrap()
    );
    let new = git_doc("src/renamed.txt");
    assert_eq!(store.rename_doc(&a.doc, &new).unwrap(), 1);
    assert!(store.list(&a.doc).unwrap().is_empty());
    a.doc = new;
    let reload = MarkStore::for_git_common_dir(&common).unwrap();
    assert_eq!(reload.get(&a.id).unwrap(), Some(a.clone()));
    assert_eq!(reload.list_all().unwrap().len(), 2);
    assert!(reload.remove(&a.id).unwrap());
    assert!(!store.remove(&a.id).unwrap());
    assert!(!store.update_fingerprint(&a.id, a.fingerprint).unwrap());
    assert_eq!(store.list_all().unwrap(), [b]);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for file in ["marks.json", "marks.lock"] {
            let m = common.join("vwt/marks").join(file).metadata().unwrap();
            assert_eq!(m.permissions().mode() & 0o777, 0o600);
        }
    }
}

#[test]
fn standalone_discovery_preserves_normal_snippets_and_redacts_on_move() {
    let tmp = tempdir().unwrap();
    let mut env = WtEnv::empty();
    env.xdg_data_home = Some(tmp.path().join("data"));
    let file = tmp.path().join("notes.txt");
    fs::write(&file, "").unwrap();
    let store = PersistentMarkStore::discover_for_path(&file, &env).unwrap();
    let r = mark(standalone(&file));
    assert!(store.list(&r.doc).unwrap().is_empty());
    assert!(!env.vwt_data_dir().unwrap().exists());
    store.put(r.clone()).unwrap();
    let path = env.vwt_data_dir().unwrap().join("marks/nogit/marks.json");
    assert!(
        fs::read_to_string(&path)
            .unwrap()
            .contains(&"ab".repeat(32))
    );
    let reload = PersistentMarkStore::for_standalone(&env).unwrap();
    assert_eq!(reload.list_all().unwrap(), [r.clone()]);
    let new = tmp.path().join("id_rsa");
    fs::rename(file, &new).unwrap();
    assert_eq!(reload.rename_doc(&r.doc, &standalone(&new)).unwrap(), 1);
    assert!(
        !fs::read_to_string(path)
            .unwrap()
            .contains("private fragment")
    );
}

#[test]
fn broken_git_marker_in_parent_never_routes_to_standalone() {
    let tmp = tempdir().unwrap();
    let mut env = WtEnv::empty();
    env.home = Some(tmp.path().into());
    fs::write(tmp.path().join(".git"), "gitdir: missing\n").unwrap();
    let nested = tmp.path().join("nested");
    fs::create_dir(&nested).unwrap();
    assert!(PersistentMarkStore::discover_for_path(&nested.join("x"), &env).is_err());
    assert!(!env.vwt_data_dir().unwrap().exists());
}

#[test]
fn sensitive_paths_keep_coordinates_and_digests_but_no_snippet() {
    let tmp = tempdir().unwrap();
    let store = PersistentMarkStore::for_git_common_dir(tmp.path()).unwrap();
    let path = tmp.path().join("vwt/marks/marks.json");
    for name in [".env", "dir/id_rsa", "secrets.toml"] {
        let mut r = mark(git_doc(name));
        let saved = store.put(r.clone()).unwrap();
        r.fingerprint.snippet = None;
        assert_eq!(saved, r);
        assert!(
            !fs::read_to_string(&path)
                .unwrap()
                .contains("private fragment")
        );
        r.fingerprint.line_hint += 1;
        let mut fp = r.fingerprint.clone();
        fp.snippet = Some("new fragment".into());
        assert!(store.update_fingerprint(&r.id, fp).unwrap());
        assert!(!fs::read_to_string(&path).unwrap().contains("new fragment"));
        assert_eq!(store.get(&r.id).unwrap(), Some(r));
    }
}

#[test]
fn rejects_unsafe_keys_and_preserves_unreadable_documents() {
    let tmp = tempdir().unwrap();
    let store = PersistentMarkStore::for_git_common_dir(tmp.path()).unwrap();
    for bad in [
        "",
        "../x",
        "x/../y",
        "/x",
        "a\\b",
        "x/.GIT/config",
        "x\0y",
        "x//y",
        "C:/x",
    ] {
        assert!(store.put(mark(git_doc(bad))).is_err(), "{bad:?}");
    }
    let r = mark(git_doc("x"));
    store.put(r.clone()).unwrap();
    let path = tmp.path().join("vwt/marks/marks.json");
    for text in [
        r#"{"schema":2,"marks":[]}"#,
        r#"{"schema":1,"marks":[],"unknown":true}"#,
        "{",
    ] {
        fs::write(&path, text).unwrap();
        assert!(matches!(store.list_all(), Err(WtError::ConfigParse { .. })));
        assert!(matches!(
            store.put(r.clone()),
            Err(WtError::ConfigParse { .. })
        ));
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
    }
}

#[cfg(unix)]
#[test]
fn refuses_symlinks_in_storage() {
    for name in [
        "vwt",
        "vwt/marks",
        "vwt/marks/marks.json",
        "vwt/marks/marks.lock",
    ] {
        let tmp = tempdir().unwrap();
        let store = PersistentMarkStore::for_git_common_dir(tmp.path()).unwrap();
        let link = tmp.path().join(name);
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        let target = tmp.path().join("target");
        if link.extension().is_some() {
            fs::write(&target, b"").unwrap();
        } else {
            fs::create_dir(&target).unwrap();
        }
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(store.list_all().is_err());
        assert!(store.put(mark(git_doc("x"))).is_err());
        assert!(link.is_symlink());
    }
}

#[test]
fn simultaneous_writers_preserve_all_marks() {
    let tmp = tempdir().unwrap();
    let store = PersistentMarkStore::for_git_common_dir(tmp.path()).unwrap();
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| store.put(mark(git_doc("a"))).unwrap());
        }
    });
    assert_eq!(store.list_all().unwrap().len(), 8);
}

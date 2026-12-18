use super::*;
use tempfile::tempdir;
fn req<'a>(name: &'a str, bytes: &'a [u8]) -> RecordRequest<'a> {
    RecordRequest {
        worktree_key: "k",
        rel_path: Path::new(name),
        bytes,
        reason: HistoryReason::Save,
        label: None,
        op_id: None,
        is_delete: false,
    }
}
fn delete<'a>(name: &'a str, bytes: &'a [u8]) -> RecordRequest<'a> {
    RecordRequest {
        reason: HistoryReason::BeforeDelete,
        is_delete: true,
        ..req(name, bytes)
    }
}
fn store(root: &Path) -> LocalHistoryStore {
    LocalHistoryStore::open_at(&root.join("store"), HistoryPrefs::default()).unwrap()
}
fn noise(seed: u32) -> Vec<u8> {
    let mut state = seed;
    (0..1024 * 1024)
        .map(|_| {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            (state >> 24) as u8
        })
        .collect()
}
#[test]
fn exact_roundtrip_and_reversible_restore() {
    let t = tempdir().unwrap();
    let s = store(t.path());
    for (i, data) in [
        b"one\r\ntwo\n\x80".as_slice(),
        b"\xff\xfeA\x00",
        b"\x00\x80\xff",
        &noise(3),
    ]
    .iter()
    .enumerate()
    {
        let file = format!("a{i}");
        let path = Path::new(&file);
        let result = s.record_bytes(req(&file, data)).unwrap();
        if i >= 2 {
            assert_eq!(result, CaptureOutcome::ExcludedBinary)
        } else {
            assert!(matches!(result, CaptureOutcome::Saved(_)))
        }
        s.record_bytes(delete(&file, data)).unwrap();
        fs::write(t.path().join(path), b"new\0").unwrap();
        s.restore_revision(t.path(), "k", path, 1, "restore")
            .unwrap();
        assert_eq!(fs::read(t.path().join(path)).unwrap(), *data);
        let (saved, raw) = s.show_revision("k", path, 1).unwrap();
        assert_eq!(saved.reason, HistoryReason::BeforeRestore);
        assert_eq!(raw, b"new\0");
    }
}
#[test]
fn canonical_keys_and_deleted_subtrees() {
    let t = tempdir().unwrap();
    let s = store(t.path());
    let dir = Path::new("src").join("a");
    let native = dir.join("file.rs");
    let git = Path::new("src/a/file.rs");
    assert_eq!(store::path_text(&native).unwrap(), "src/a/file.rs");
    s.record_bytes(delete(native.to_str().unwrap(), b"original"))
        .unwrap();
    s.record_bytes(delete("src/ab/file.rs", b"other")).unwrap();
    assert_eq!(s.list_file("k", git).unwrap().entries.len(), 1);
    for prefix in [Path::new("src/a"), &dir, git] {
        let deleted = s.list_deleted("k", Some(prefix)).unwrap();
        assert_eq!(deleted.len(), 1);
        assert_eq!(deleted[0].rel_path.to_str(), Some("src/a/file.rs"));
    }
    s.restore_revision(t.path(), "k", git, 1, "restore")
        .unwrap();
    assert_eq!(fs::read(t.path().join(native)).unwrap(), b"original");
}
#[test]
fn tree_delete_one_pack_and_restore() {
    let t = tempdir().unwrap();
    let s = store(t.path());
    let root = t.path();
    fs::create_dir_all(root.join("dir/sub")).unwrap();
    for file in ["dir/sub/a", "dir/b", "dir/ignored"] {
        fs::write(root.join(file), file).unwrap()
    }
    let r = s
        .capture_before_delete_tree(root, "k", &["dir".into(), "dir/b".into()], "op", &|p| {
            p.ends_with("ignored")
        })
        .unwrap();
    assert_eq!((r.saved_files, r.excluded_gitignored), (2, 1));
    assert_eq!(fs::read_dir(s.blobs()).unwrap().count(), 1);
    fs::remove_dir_all(root.join("dir")).unwrap();
    let list = s.list_deleted("k", Some(Path::new("dir/sub"))).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].op_id.as_deref(), Some("op"));
    s.restore_revision(root, "k", &list[0].rel_path, 1, "restore")
        .unwrap();
    assert_eq!(fs::read(root.join("dir/sub/a")).unwrap(), b"dir/sub/a");
}
#[test]
fn rename_move_secret_purge() {
    let t = tempdir().unwrap();
    let s = store(t.path());
    let a = Path::new("a");
    let b = Path::new("b");
    s.record_bytes(req("a", b"one")).unwrap();
    s.record_bytes(req("a", b"two")).unwrap();
    s.record_move("k", a, "new", b, "move").unwrap();
    assert_eq!(s.rebind_worktree_lineage("new", "other").unwrap(), 3);
    assert_eq!(s.show_revision("other", b, 3).unwrap().1, b"one");
    assert_eq!(
        s.list_file("other", b).unwrap().entries[0]
            .old_rel_path
            .as_deref(),
        Some(a)
    );
    s.record_rename("other", b, Path::new(".env"), "rename")
        .unwrap();
    assert!(s.list_file("other", b).unwrap().secret_warning.is_some());
    s.purge_path("other", b).unwrap();
    assert_eq!(s.status().unwrap().total_bytes, 0);
    assert_eq!(fs::read_dir(s.blobs()).unwrap().count(), 0)
}
fn scan(path: &Path, canaries: &[String]) -> usize {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(path).unwrap().permissions().mode() & 0o777,
            if path.is_dir() { 0o700 } else { 0o600 }
        );
    }
    if path.is_dir() {
        return fs::read_dir(path)
            .unwrap()
            .map(|e| scan(&e.unwrap().path(), canaries))
            .sum();
    }
    let check = |bytes: &[u8]| {
        for c in canaries {
            assert!(
                !bytes.windows(c.len()).any(|w| w == c.as_bytes()),
                "{}",
                path.display()
            )
        }
    };
    let raw = fs::read(path).unwrap();
    check(&raw);
    let mut decoded = 0;
    if path.extension().is_some_and(|e| e == "dat") {
        let mut frame = &raw[..];
        while !frame.is_empty() {
            let size = u64::from_le_bytes(frame[..8].try_into().unwrap()) as usize;
            let end = blobs::HEADER + size;
            let payload = &frame[blobs::HEADER..end];
            if frame[76] == 1 {
                let mut out = vec![];
                flate2::read::ZlibDecoder::new(payload)
                    .read_to_end(&mut out)
                    .unwrap();
                check(&out);
                decoded += 1
            }
            frame = &frame[end..]
        }
    }
    decoded
}
#[test]
fn never_persist_secrets_even_compressed() {
    let t = tempdir().unwrap();
    let s = store(t.path());
    let root = t.path();
    fs::create_dir_all(root.join("files/.aws")).unwrap();
    let mut canaries = vec![];
    for (i, file) in [
        ".env",
        "api.token",
        "id_ed25519",
        "secrets.toml",
        ".aws/credentials",
    ]
    .iter()
    .enumerate()
    {
        let rel = format!("files/{file}");
        let canary = format!("DO-NOT-STORE-{i}-8ae5b90bac");
        let data = canary.repeat(200);
        fs::write(root.join(&rel), &data).unwrap();
        assert_eq!(
            s.record_bytes(req(&rel, data.as_bytes())).unwrap(),
            CaptureOutcome::ExcludedSecret
        );
        canaries.push(canary)
    }
    fs::write(root.join("files/normal"), vec![65; 10000]).unwrap();
    fs::write(root.join("files/raw"), b"abc").unwrap();
    fs::write(root.join("files/large"), noise(7)).unwrap();
    let r = s
        .capture_before_delete_tree(root, "k", &["files".into()], "op", &|_| false)
        .unwrap();
    assert_eq!((r.excluded_secrets, r.saved_files), (5, 3));
    let (_guard, _db) = s.db().unwrap();
    assert!(scan(&s.root, &canaries) > 0)
}
#[test]
fn quarantine_reopens_cleanly() {
    let t = tempdir().unwrap();
    let s = store(t.path());
    s.record_bytes(req("f", b"old")).unwrap();
    fs::write(s.root.join("index.db"), b"broken database").unwrap();
    let s = store(t.path());
    let status = s.status().unwrap();
    let StoreWarning::Quarantined { backup_dir, .. } = &status.warnings[0];
    assert_eq!(
        fs::read(backup_dir.join("index.db")).unwrap(),
        b"broken database"
    );
    assert_eq!(status.entry_count, 0);
    s.record_bytes(req("f", b"new")).unwrap();
    assert_eq!(s.status().unwrap().entry_count, 1)
}
#[test]
fn concurrent_independent_connections() {
    let t = tempdir().unwrap();
    let root = t.path();
    let barrier = std::sync::Barrier::new(4);
    std::thread::scope(|scope| {
        for i in 0..4 {
            let barrier = &barrier;
            scope.spawn(move || {
                barrier.wait();
                let s = store(root);
                for j in 0..10 {
                    s.record_bytes(req("file", format!("{i}:{j}").as_bytes()))
                        .unwrap();
                }
                s.record_bytes(delete("bin", &noise(i))).unwrap();
            });
        }
    });
    let s = store(root);
    assert_eq!(s.status().unwrap().entry_count, 44);
    for e in s.timeline(WorktreeScope::All).unwrap() {
        s.read_blob(&e.sha256.unwrap()).unwrap();
    }
}
#[test]
fn quota_and_pinning() {
    let t = tempdir().unwrap();
    let mut s = store(t.path());
    s.prefs.max_bytes = 100;
    s.record_bytes(req("text", &[42; 70])).unwrap();
    s.record_bytes(delete("bin", &[0; 26])).unwrap();
    assert_eq!(s.run_gc(now() as u64).unwrap().removed_entries, 1);
    assert_eq!(s.status().unwrap().binary_bytes, 0);
    s.add_label("k", "pin", Some(Path::new("text")), None)
        .unwrap();
    s.prefs.max_bytes = 1;
    s.run_gc(u64::MAX).unwrap();
    assert_eq!(s.status().unwrap().total_bytes, 70);
    s.remove_label("pin").unwrap();
    assert_eq!(s.run_gc(u64::MAX).unwrap().reclaimed_bytes, 70);
    assert_eq!(s.status().unwrap().entry_count, 0)
}
#[test]
fn nongit() {
    let t = tempdir().unwrap();
    let mut env = WtEnv::empty();
    env.home = Some(t.path().into());
    let s = LocalHistoryStore::open_nogit(&env, HistoryPrefs::default()).unwrap();
    assert_eq!(Some(s.root.clone()), env.history_nogit_dir());
    s.record_bytes(req("file", b"original")).unwrap();
    s.restore_revision(t.path(), "k", Path::new("file"), 1, "op")
        .unwrap();
    assert_eq!(fs::read(t.path().join("file")).unwrap(), b"original")
}
#[cfg(unix)]
#[test]
fn readonly_and_symlinks() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let t = tempdir().unwrap();
    let s = store(t.path());
    let root = t.path();
    fs::write(root.join("f"), b"data").unwrap();
    symlink(root, root.join("link")).unwrap();
    let capture =
        |path: &str| s.capture_before_delete_tree(root, "k", &[path.into()], "op", &|_| false);
    assert_eq!(capture("link/f").unwrap().skipped_symlinks, 1);
    assert_eq!(capture("link").unwrap().skipped_symlinks, 1);
    fs::set_permissions(&s.root, fs::Permissions::from_mode(0o500)).unwrap();
    assert!(capture("f").is_err());
    fs::set_permissions(&s.root, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(s.status().unwrap().entry_count, 0)
}
#[test]
fn damaged_deduplicated_blob_refuses_delete() {
    let t = tempdir().unwrap();
    let s = store(t.path());
    s.record_bytes(req("a", b"precious")).unwrap();
    let pack = fs::read_dir(s.blobs())
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    fs::write(pack, b"damaged").unwrap();
    fs::write(t.path().join("b"), b"precious").unwrap();
    assert!(
        s.capture_before_delete_tree(t.path(), "k", &["b".into()], "op", &|_| false)
            .is_err()
    );
    assert!(s.list_deleted("k", None).unwrap().is_empty());
}
#[test]
fn compact_shared_pack_and_reclaim_loose() {
    let t = tempdir().unwrap();
    let mut s = store(t.path());
    for (name, data) in [("a", b"alpha".as_slice()), ("b", b"bravo")] {
        fs::write(t.path().join(name), data).unwrap();
    }
    s.capture_before_delete_tree(t.path(), "k", &["a".into(), "b".into()], "op", &|_| false)
        .unwrap();
    s.add_label("k", "pin", Some(Path::new("b")), None).unwrap();
    let raw = noise(13);
    let path = blobs::loose(&s.blobs(), &blobs::digest(&raw)).unwrap();
    s.record_bytes(delete("blob", &raw)).unwrap();
    assert!(path.exists());
    s.prefs.max_bytes = 5;
    let report = s.run_gc(now() as u64).unwrap();
    assert!(!path.exists());
    assert_eq!(report.compacted_packs, 1);
    assert_eq!(s.show_revision("k", Path::new("b"), 1).unwrap().1, b"bravo");
}
#[test]
fn diff_coalescing_and_markers() {
    let t = tempdir().unwrap();
    let s = store(t.path());
    let a = b"one\ntwo\n";
    let b = b"one\nthree\nfour\n";
    s.record_bytes(req("a", a)).unwrap();
    assert!(matches!(
        s.record_bytes(req("a", a)).unwrap(),
        CaptureOutcome::Coalesced(_)
    ));
    s.record_bytes(req("a", b)).unwrap();
    let (e, _) = s.show_revision("k", Path::new("a"), 1).unwrap();
    assert_eq!((e.lines_added, e.lines_removed), (2, 1));
    let d = unified_diff(a, b, "old", "new");
    assert_eq!(
        d.unified,
        "--- old\n+++ new\n@@ -1,2 +1,3 @@\n one\n-two\n+three\n+four\n"
    );
    assert!(unified_diff(b"\0", a, "a", "b").is_binary);
    s.record_marker("k", Some("op"), HistoryReason::Pull, None)
        .unwrap();
    assert!(s.timeline(WorktreeScope::All).unwrap()[0].is_marker_only)
}

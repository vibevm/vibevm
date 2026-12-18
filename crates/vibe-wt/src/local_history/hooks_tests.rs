use super::{hooks::*, *};
use std::process::Command;

fn git(root: &Path, args: &[&str]) {
    let mut cmd = Command::new("git");
    for var in crate::git::INHERITED_GIT_PATH_VARS {
        cmd.env_remove(var);
    }
    assert!(cmd.current_dir(root).args(args).status().unwrap().success());
}
fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-q"]);
    fs::write(root.join("tracked"), "first").unwrap();
    fs::write(root.join(".gitignore"), "ignored/\n").unwrap();
    git(root, &["add", "."]);
    git(
        root,
        &[
            "-c",
            "user.name=test",
            "-c",
            "user.email=test@example.com",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-qm",
            "init",
        ],
    );
    dir
}
fn key(root: &Path) -> String {
    crate::git::canonicalize_with_parents(root)
        .to_string_lossy()
        .into_owned()
}
fn store(root: &Path) -> LocalHistoryStore {
    LocalHistoryStore::open_git(&root.join(".git"), HistoryPrefs::default()).unwrap()
}
fn blobs(s: &LocalHistoryStore) -> i64 {
    let (_guard, db) = s.db().unwrap();
    db.query_row("SELECT count(*) FROM blobs", [], |r| r.get(0))
        .unwrap()
}
fn capture(root: &Path, env: &WtEnv) {
    before_worktree_mutation(
        &root.join(".git"),
        root,
        env,
        Some("op"),
        HistoryReason::BeforeMerge,
        Some("label"),
    );
}
#[test]
fn clean_and_external_markers_only() {
    let dir = repo();
    let root = dir.path();
    capture(root, &WtEnv::empty());
    let s = store(root);
    let events = s.timeline(WorktreeScope::One(key(root))).unwrap();
    assert_eq!(events.len(), 1);
    assert!(events[0].is_marker_only);
    assert_eq!(events[0].reason, HistoryReason::BeforeMerge);
    record_external_label(&root.join(".git"), root, &WtEnv::empty(), None, "shell");
    let events = s.timeline(WorktreeScope::All).unwrap();
    assert_eq!(events[0].label.as_deref(), Some("shell"));
    assert_eq!(blobs(&s), 0);
}
#[test]
fn dirty_untracked_and_ignored_policy() {
    let dir = repo();
    let root = dir.path();
    fs::write(root.join("tracked"), b"raw\r\n").unwrap();
    fs::write(root.join("untracked file"), b"other").unwrap();
    fs::write(root.join(".env"), "private-value").unwrap();
    fs::create_dir(root.join("ignored")).unwrap();
    fs::write(root.join("ignored/item"), "ignored").unwrap();
    capture(root, &WtEnv::empty());
    let s = store(root);
    let items = s.timeline(WorktreeScope::All).unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(blobs(&s), 2);
    for (name, bytes) in [("tracked", "raw\r\n"), ("untracked file", "other")] {
        let (entry, raw) = s.show_revision(&key(root), Path::new(name), 1).unwrap();
        assert_eq!(raw, bytes.as_bytes());
        assert_eq!(entry.op_id.as_deref(), Some("op"));
        assert_eq!(entry.label.as_deref(), Some("label"));
    }
    let mut env = WtEnv::empty();
    let config = root.join(".git/prefs.toml");
    env.config_path = Some(config.clone());
    fs::write(&config, "[history]\nenabled=false").unwrap();
    capture(root, &env);
    assert_eq!(s.timeline(WorktreeScope::All).unwrap().len(), 2);
    fs::write(config, "[history]\ninclude_gitignored=true").unwrap();
    capture(root, &env);
    assert_eq!(blobs(&s), 3);
    assert_eq!(
        s.show_revision(&key(root), Path::new("ignored/item"), 1)
            .unwrap()
            .1,
        b"ignored"
    );
}
#[test]
fn targeted_raw_bytes_only() {
    let dir = repo();
    let root = dir.path();
    let raw = b"\x00\xff\r\n";
    fs::write(root.join("binary"), raw).unwrap();
    fs::write(root.join(".env"), "private").unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("tracked", root.join("link")).unwrap();
        std::os::unix::fs::symlink(".", root.join("parent")).unwrap();
    }
    let paths = [
        "binary",
        "binary",
        "missing",
        "link",
        "parent/tracked",
        "../tracked",
        ".env",
    ]
    .map(PathBuf::from);
    before_paths_mutation(
        &root.join(".git"),
        root,
        &WtEnv::empty(),
        &paths,
        Some("rollback"),
        HistoryReason::BeforeRollback,
        None,
    );
    let s = store(root);
    assert_eq!(s.timeline(WorktreeScope::All).unwrap().len(), 1);
    let (entry, bytes) = s.show_revision(&key(root), &paths[0], 1).unwrap();
    assert_eq!(bytes, raw);
    assert!(!entry.is_deleted);
    assert_eq!(entry.op_id.as_deref(), Some("rollback"));
}
#[test]
fn move_swap_and_transfer_reuse_blobs() {
    let dir = repo();
    let root = dir.path();
    let common = root.join(".git");
    let env = WtEnv::empty();
    let [a, b, c] = ["a", "b", "c"].map(|name| root.join(name));
    let paths = [PathBuf::from("file")];
    for (wt, text) in [(&a, "one"), (&a, "two"), (&b, "three")] {
        fs::create_dir_all(wt).unwrap();
        fs::write(wt.join("file"), text).unwrap();
        before_paths_mutation(
            &common,
            wt,
            &env,
            &paths,
            None,
            HistoryReason::BeforeUndo,
            None,
        );
    }
    let s = store(root);
    let history = |wt: &Path| {
        s.list_file(&key(wt), &paths[0])
            .unwrap()
            .entries
            .into_iter()
            .map(|e| e.id)
            .collect::<Vec<_>>()
    };
    let first = history(&a);
    let second = history(&b);
    assert_eq!(first.len(), 2);
    assert_eq!(blobs(&s), 3);
    fs::rename(&a, &c).unwrap();
    rebind_worktree_path(&common, &env, &a, &c);
    assert!(history(&a).is_empty());
    assert_eq!(history(&c), first);
    fs::create_dir(&a).unwrap();
    fs::copy(c.join("file"), a.join("file")).unwrap();
    copy_transferred_lineage(&common, &env, &c, &a, &paths, Some("transfer"));
    let (child, bytes) = s.show_revision(&key(&a), &paths[0], 1).unwrap();
    assert_eq!(child.reason, HistoryReason::Transferred);
    assert_eq!(child.op_id.as_deref(), Some("transfer"));
    assert_eq!(bytes, b"two");
    assert_eq!(
        child.sha256,
        s.show_revision(&key(&c), &paths[0], 1).unwrap().0.sha256
    );
    swap_worktree_paths(&common, &env, &b, &c);
    assert_eq!(history(&b), first);
    assert_eq!(history(&c), second);
    assert_eq!(blobs(&s), 3);
}

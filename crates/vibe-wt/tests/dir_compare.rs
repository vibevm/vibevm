#![deny(unsafe_code)]
use std::{
    fs,
    path::Path,
    process::Command,
    time::{Duration, UNIX_EPOCH},
};
use tempfile::{TempDir, tempdir};
use vibe_wt::{
    WtEnv,
    git_client::{DirCompareMethod::*, DirEntryStatus::*, SyncDirection::*, *},
};

fn put(root: &Path, path: &str, data: impl AsRef<[u8]>) {
    let p = root.join(path);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, data).unwrap();
}
fn git(root: &Path, args: &[&str]) {
    let result = Command::new("git")
        .current_dir(root)
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.org",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.autocrlf=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{:?}",
        String::from_utf8_lossy(&result.stderr)
    );
}
fn repo() -> TempDir {
    let dir = tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-b", "base"]);
    put(root, ".gitignore", "target/\n");
    put(root, "sub/a", "abc");
    put(root, "sub/b", "old");
    put(root, "sub/c", "same");
    put(root, ".env.test", b"a\0b");
    git(root, &["add", "-f", "."]);
    git(root, &["commit", "-m", "base"]);
    dir
}
fn env(home: &Path) -> WtEnv {
    let mut env = WtEnv::empty();
    env.home = Some(home.into());
    env.xdg_data_home = Some(home.join("data"));
    env.xdg_config_home = Some(home.join("config"));
    env
}
fn states(entries: &[DirDiffEntry]) -> Vec<(&str, DirEntryStatus)> {
    entries
        .iter()
        .map(|e| (e.rel_path.as_str(), e.status))
        .collect()
}

#[test]
fn dir_compare_bounded_files_and_blobs() {
    let d = repo();
    let root = d.path();
    for git in [true, false] {
        let read = |path: &str, n| {
            if git {
                read_revision_blob_bounded(root, "base", path, n)
            } else {
                read_worktree_file_bounded(root, path, n)
            }
        };
        assert_eq!(read("missing", 3).unwrap(), None);
        assert_eq!(read("sub/a", 3).unwrap().unwrap().bytes, b"abc");
        let short = read(".env.test", 2).unwrap().unwrap();
        assert!(
            short.bytes.is_empty()
                && short.truncated
                && short.is_protected_secret
                && !short.is_binary
        );
        assert_eq!(short.total_bytes, 3);
        let full = read(".env.test", 3).unwrap().unwrap();
        assert!(full.is_binary && full.is_protected_secret && !full.truncated);
        assert!(read("../escape", 10).is_err());
    }
    assert!(read_revision_blob_bounded(root, "bogus", "sub/a", 10).is_err());
}
#[test]
fn dir_compare_methods_and_order() {
    let a = tempdir().unwrap();
    let b = tempdir().unwrap();
    let (a, b) = (a.path(), b.path());
    put(a, "deep/nested/a", "left");
    put(b, "deep/nested/b", "right");
    put(a, "d", "abcd");
    put(b, "d", "abce");
    for root in [a, b] {
        put(root, "equal", "text");
        fs::File::options()
            .write(true)
            .open(root.join("d"))
            .unwrap()
            .set_modified(UNIX_EPOCH + Duration::from_secs(1234567890))
            .unwrap();
    }
    put(a, "deep/.git/config", "ignore");
    #[cfg(unix)]
    std::os::unix::fs::symlink(a, a.join("deep/loop")).unwrap();
    for method in [Quick, SizeOnly] {
        assert_eq!(
            compare_dirs_recursive(a, b, method).unwrap()[0].status,
            Equal
        );
    }
    let rows = compare_dirs_recursive(a, b, ThoroughSha256).unwrap();
    assert_eq!(
        states(&rows),
        [
            ("d", Different),
            ("deep/nested/a", LeftOnly),
            ("deep/nested/b", RightOnly),
            ("equal", Equal)
        ]
    );
    assert_eq!(rows[1].left_size, Some(4));
    assert_eq!(rows[1].right_size, None);
}
#[test]
fn dir_compare_git_branch_and_index() {
    let d = repo();
    let root = d.path();
    fs::remove_file(root.join("sub/a")).unwrap();
    put(root, "sub/b", "new");
    put(root, "sub/d", "new");
    put(root, "sub/target/artifact", "ignored");
    put(root, "sub/e", "staged");
    git(root, &["add", "sub/e"]);
    let entries = compare_dir_with_revision(root, "base", Some("sub/"), true).unwrap();
    assert_eq!(
        states(&entries),
        [
            ("sub/a", LeftOnly),
            ("sub/b", Different),
            ("sub/c", Equal),
            ("sub/d", RightOnly),
            ("sub/e", RightOnly)
        ]
    );
    let all = compare_dir_with_revision(root, "HEAD", None, false).unwrap();
    assert_eq!(
        states(&all),
        [
            (".env.test", Equal),
            (".gitignore", Equal),
            ("sub/a", LeftOnly),
            ("sub/b", Different),
            ("sub/c", Equal),
            ("sub/e", RightOnly)
        ]
    );
}
#[test]
fn dir_compare_sync_new_and_overwrite() {
    let a = tempdir().unwrap();
    let b = tempdir().unwrap();
    let home = tempdir().unwrap();
    let (a, b) = (a.path(), b.path());
    let env = env(home.path());
    put(a, "nested/file", "new");
    put(b, "right", "reverse");
    put(a, "text", "replacement");
    put(b, "text", "original");
    let entries = compare_dirs_recursive(a, b, ThoroughSha256).unwrap();
    let sync = |i: usize, d| sync_dir_diff_entry(SyncSource::Dir(a), b, &entries[i], d, &env);
    assert_eq!(sync(0, LeftToRight).unwrap(), SyncOutcome::Created);
    assert_eq!(fs::read(b.join("nested/file")).unwrap(), b"new");
    assert!(sync(0, LeftToRight).is_err());
    assert_eq!(sync(1, RightToLeft).unwrap(), SyncOutcome::Created);
    assert_eq!(fs::read(a.join("right")).unwrap(), b"reverse");
    let SyncOutcome::Overwritten(receipt) = sync(2, LeftToRight).unwrap() else {
        panic!()
    };
    assert_eq!(fs::read(b.join("text")).unwrap(), b"replacement");
    undo_reversible_revert(b, &env, &receipt).unwrap();
    assert_eq!(fs::read(b.join("text")).unwrap(), b"original");
}
#[test]
fn dir_compare_sync_read_only_revision() {
    let d = repo();
    let root = d.path();
    let home = tempdir().unwrap();
    let env = env(home.path());
    put(root, "sub/a", "unsaved");
    fs::remove_file(root.join("sub/b")).unwrap();
    let entries = compare_dir_with_revision(root, "HEAD", Some("sub"), false).unwrap();
    let sync = |i: usize, d| {
        sync_dir_diff_entry(
            SyncSource::Revision {
                worktree_root: root,
                rev: "HEAD",
            },
            root,
            &entries[i],
            d,
            &env,
        )
    };
    assert!(
        sync(0, RightToLeft)
            .unwrap_err()
            .to_string()
            .contains("read-only")
    );
    let SyncOutcome::Overwritten(receipt) = sync(0, LeftToRight).unwrap() else {
        panic!()
    };
    assert_eq!(fs::read(root.join("sub/a")).unwrap(), b"abc");
    undo_reversible_revert(root, &env, &receipt).unwrap();
    assert_eq!(fs::read(root.join("sub/a")).unwrap(), b"unsaved");
    assert_eq!(sync(1, LeftToRight).unwrap(), SyncOutcome::Created);
    assert_eq!(fs::read(root.join("sub/b")).unwrap(), b"old");
}
#[cfg(unix)]
#[test]
fn dir_compare_skips_replaced_git_directory() {
    let d = repo();
    let root = d.path();
    fs::rename(root.join("sub"), root.join("moved")).unwrap();
    std::os::unix::fs::symlink(root.join("moved"), root.join("sub")).unwrap();
    let rows = compare_dir_with_revision(root, "HEAD", None, false).unwrap();
    assert_eq!(rows.iter().filter(|e| e.status == LeftOnly).count(), 3);
}

#[cfg(unix)]
#[test]
fn dir_compare_refuses_symlinks() {
    use std::os::unix::fs::symlink;
    let a = tempdir().unwrap();
    let b = tempdir().unwrap();
    let outside = tempdir().unwrap();
    put(a.path(), "dir/file", "new");
    put(outside.path(), "file", "old");
    let rows = compare_dirs_recursive(a.path(), b.path(), SizeOnly).unwrap();
    symlink(outside.path(), b.path().join("dir")).unwrap();
    assert!(
        sync_dir_diff_entry(
            SyncSource::Dir(a.path()),
            b.path(),
            &rows[0],
            LeftToRight,
            &WtEnv::empty()
        )
        .is_err()
    );
    symlink(outside.path().join("file"), b.path().join("leaf")).unwrap();
    assert!(read_worktree_file_bounded(b.path(), "leaf", 20).is_err());
    assert_eq!(fs::read(outside.path().join("file")).unwrap(), b"old");
}

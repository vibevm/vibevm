#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

use vibe_wt::ops_trash::{
    RollbackFileKind, RollbackTrashManifest, list_rollback_snapshots, restore_rollback_snapshot,
    stage_rollback_snapshot,
};

#[test]
fn g2a_frozen_rollback_trash_exports_exist() {
    let _ = (
        std::any::type_name::<RollbackFileKind>(),
        std::any::type_name::<RollbackTrashManifest>(),
        stage_rollback_snapshot as fn(&_, &_, Option<&str>, &[_], u64) -> _,
        list_rollback_snapshots as fn(&_) -> _,
        restore_rollback_snapshot as fn(&_, &str, bool) -> _,
    );
}

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use vibe_wt::ops_trash::{trash_empty, trash_status};

fn git(root: &Path, args: &[&str]) -> Vec<u8> {
    let out = Command::new("git")
        .current_dir(root)
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}
fn repo() -> tempfile::TempDir {
    let t = tempfile::tempdir().unwrap();
    git(t.path(), &["init", "-qb", "main"]);
    git(t.path(), &["config", "user.name", "Test User"]);
    git(t.path(), &["config", "user.email", "test@example.invalid"]);
    git(t.path(), &["config", "core.autocrlf", "false"]);
    fs::write(t.path().join("text"), "base\n").unwrap();
    git(t.path(), &["add", "text"]);
    git(t.path(), &["commit", "-qm", "initial"]);
    t
}
fn metadata(root: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    fn walk(base: &Path, p: &Path, out: &mut BTreeMap<PathBuf, Option<Vec<u8>>>) {
        for e in fs::read_dir(p).unwrap() {
            let p = e.unwrap().path();
            let m = fs::symlink_metadata(&p).unwrap();
            let bytes = if m.is_dir() {
                None
            } else if m.is_symlink() {
                Some(
                    fs::read_link(&p)
                        .unwrap()
                        .as_os_str()
                        .as_encoded_bytes()
                        .to_vec(),
                )
            } else {
                Some(fs::read(&p).unwrap())
            };
            out.insert(p.strip_prefix(base).unwrap().to_owned(), bytes);
            if m.is_dir() {
                walk(base, &p, out);
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}
fn stage(root: &Path, paths: &[&str]) -> RollbackTrashManifest {
    stage_rollback_snapshot(
        &root.join(".git"),
        root,
        Some("main"),
        &paths.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        86400,
    )
    .unwrap()
}
fn cli(root: &Path, args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_vwt"))
        .current_dir(root)
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("VWT_PLAIN", "1")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn g2a_rollback_trash_stage_list_restore_and_sha256_verify() {
    let t = repo();
    let r = t.path();
    let c = r.join(".git");
    let before = metadata(&c);
    assert!(list_rollback_snapshots(&c).unwrap().is_empty());
    assert_eq!(trash_status(&c).unwrap(), serde_json::json!([]));
    assert_eq!(metadata(&c), before);
    fs::write(r.join("text"), b"staged\r\n").unwrap();
    git(r, &["add", "text"]);
    let index = git(r, &["ls-files", "--stage", "--", "text"]);
    fs::write(r.join("text"), b"working\r\n").unwrap();
    fs::write(r.join("exec"), b"#!/bin/sh\necho original\n").unwrap();
    fs::write(r.join("untracked"), b"outside\0git").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(r.join("exec"), fs::Permissions::from_mode(0o755)).unwrap();
        std::os::unix::fs::symlink("text", r.join("link")).unwrap();
    }
    let mut paths = vec!["text", "exec", "untracked", "absent"];
    #[cfg(unix)]
    paths.push("link");
    let m = stage(r, &paths);
    assert!(
        m.files
            .iter()
            .find(|f| f.rel_path == "untracked")
            .unwrap()
            .before_index_blob
            .is_none()
    );
    assert!(
        m.files
            .iter()
            .find(|f| f.rel_path == "text")
            .unwrap()
            .before_index_blob
            .is_some()
    );
    assert_eq!(list_rollback_snapshots(&c).unwrap(), vec![m.clone()]);
    for p in ["text", "exec", "untracked", "absent"] {
        fs::write(r.join(p), "changed").unwrap();
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(r.join("exec"), fs::Permissions::from_mode(0o644)).unwrap();
        fs::remove_file(r.join("link")).unwrap();
        std::os::unix::fs::symlink("absent", r.join("link")).unwrap();
    }
    git(r, &["add", "text", "untracked"]);
    let before = metadata(&c);
    assert_eq!(
        restore_rollback_snapshot(&c, &m.rollback_id, true).unwrap(),
        m
    );
    assert_eq!(
        metadata(&c),
        before,
        "preview wrote Git metadata or audit logs"
    );
    restore_rollback_snapshot(&c, &m.rollback_id, false).unwrap();
    assert_eq!(fs::read(r.join("text")).unwrap(), b"working\r\n");
    assert_eq!(
        fs::read(r.join("exec")).unwrap(),
        b"#!/bin/sh\necho original\n"
    );
    assert_eq!(fs::read(r.join("untracked")).unwrap(), b"outside\0git");
    assert!(!r.join("absent").exists());
    assert_eq!(git(r, &["ls-files", "--stage", "--", "text"]), index);
    assert!(git(r, &["ls-files", "--stage", "--", "untracked"]).is_empty());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::symlink_metadata(r.join("exec"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o755
        );
        assert_eq!(fs::read_link(r.join("link")).unwrap(), Path::new("text"));
    }
    assert!(list_rollback_snapshots(&c).unwrap().is_empty());
    git(r, &["reset", "--hard", "HEAD"]);
    git(r, &["checkout", "-qb", "other"]);
    fs::write(r.join("text"), "other\n").unwrap();
    git(r, &["commit", "-qam", "other"]);
    git(r, &["checkout", "main"]);
    fs::write(r.join("text"), "main\n").unwrap();
    git(r, &["commit", "-qam", "main"]);
    let merge = Command::new("git")
        .current_dir(r)
        .args(["merge", "other"])
        .output()
        .unwrap();
    assert!(!merge.status.success());
    let error = stage_rollback_snapshot(&c, r, None, &["text".into()], 0).unwrap_err();
    assert!(matches!(error, vibe_wt::WtError::InvalidInput { .. }));
    assert!(error.to_string().contains("unmerged"));
}

#[test]
fn g2a_rollback_trash_corrupt_blob_and_index_lock_refuse_and_empty_cleans() {
    let t = repo();
    let r = t.path();
    let c = r.join(".git");
    let m = stage(r, &["text"]);
    let RollbackFileKind::RegularFile { sha256, .. } = &m.files[0].before_worktree else {
        panic!()
    };
    let dir = c.join("vwt/trash/rollbacks").join(&m.rollback_id);
    let blob = dir.join("blobs").join(sha256);
    fs::write(&blob, b"corrupt").unwrap();
    fs::write(r.join("text"), b"after rollback").unwrap();
    let before = metadata(r);
    for dry in [true, false] {
        let e = restore_rollback_snapshot(&c, &m.rollback_id, dry).unwrap_err();
        assert!(e.to_string().contains("SHA-256 mismatch"), "{e}");
        assert_eq!(metadata(r), before);
    }
    fs::write(&blob, b"base\n").unwrap();
    fs::write(c.join("index.lock"), b"foreign lock").unwrap();
    let index = fs::read(c.join("index")).unwrap();
    assert!(restore_rollback_snapshot(&c, &m.rollback_id, false).is_err());
    assert_eq!(fs::read(c.join("index.lock")).unwrap(), b"foreign lock");
    assert_eq!(fs::read(c.join("index")).unwrap(), index);
    assert_eq!(fs::read(r.join("text")).unwrap(), b"after rollback");
    assert!(dir.join("manifest.json").exists());
    fs::remove_file(c.join("index.lock")).unwrap();
    let status = trash_status(&c).unwrap();
    assert!(status.is_array());
    assert_eq!(status[0]["kind"], "rollback");
    assert_eq!(status[0]["logical"], 5);
    let before = metadata(&c);
    let preview = trash_empty(&c, false, true).unwrap();
    assert_eq!(preview["entries"], status);
    assert_eq!(metadata(&c), before);
    let drained = trash_empty(&c, true, false).unwrap();
    assert_eq!(drained["removed_entries"], 1);
    assert_eq!(drained["logical_deleted_bytes"], 5);
    assert_eq!(drained["blocked_entries"], 0);
    assert!(!dir.exists());
    assert_eq!(trash_status(&c).unwrap(), serde_json::json!([]));
}

#[test]
fn g2a_changelist_cli_prints_place_branch_header_and_active_word() {
    let t = repo();
    let r = t.path();
    let created = cli(r, &["changelist", "create", "Auth", "--activate"]);
    assert_eq!(created.lines().next(), Some("wt0 : main"));
    fs::write(r.join("text"), "dirty\n").unwrap();
    let before = metadata(&r.join(".git"));
    let human = cli(r, &["changelist", "list"]);
    assert_eq!(human.lines().next(), Some("wt0 : main"));
    assert!(human.contains("Auth · active (1 file)"), "{human}");
    assert!(
        !human
            .lines()
            .any(|l| l.starts_with("* ") || l.starts_with("- "))
    );
    let json: serde_json::Value =
        serde_json::from_str(&cli(r, &["--json", "changelist", "list"])).unwrap();
    assert_eq!(json["branch"], "main");
    assert_eq!(metadata(&r.join(".git")), before);
    git(r, &["checkout", "--detach"]);
    assert_eq!(
        cli(r, &["changelist", "list"]).lines().next(),
        Some("wt0 : HEAD")
    );
    let unborn = tempfile::tempdir().unwrap();
    git(unborn.path(), &["init", "-qb", "new"]);
    assert_eq!(
        cli(unborn.path(), &["changelist", "list"]).lines().next(),
        Some("wt0 : new")
    );
}

#[test]
#[cfg(unix)]
fn g2a_trash_lock_symlink_and_linked_parent_refuse_without_writes() {
    let t = repo();
    let r = t.path();
    let c = r.join(".git");
    let m = stage(r, &["text"]);
    let outside = tempfile::tempdir().unwrap();
    let target = outside.path().join("foreign");
    fs::write(&target, b"untouched").unwrap();
    let lock = c.join("vwt/trash.lock");
    fs::remove_file(&lock).unwrap();
    std::os::unix::fs::symlink(&target, &lock).unwrap();
    let before = metadata(&c);
    for wait in [false, true] {
        assert!(trash_empty(&c, wait, false).is_err());
        assert_eq!(metadata(&c), before);
        assert_eq!(fs::read(&target).unwrap(), b"untouched");
    }
    assert_eq!(list_rollback_snapshots(&c).unwrap(), vec![m]);
    fs::remove_file(&lock).unwrap();
    fs::rename(c.join("vwt"), c.join("saved-vwt")).unwrap();
    std::os::unix::fs::symlink(outside.path(), c.join("vwt")).unwrap();
    let before = metadata(outside.path());
    assert!(trash_empty(&c, false, false).is_err());
    assert_eq!(metadata(outside.path()), before);
}

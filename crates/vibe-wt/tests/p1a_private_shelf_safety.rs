//! Drift, refusal, and private payload integrity witnesses.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
use std::{fs, path::Path, process::Command};
use vibe_wt::{
    RepoContext,
    shelf::{ShelfCaptureHooks, ShelfConflictKind, ShelfStore},
};
fn git(p: &Path, args: &[&str]) -> Vec<u8> {
    let o = Command::new("git")
        .current_dir(p)
        .args(args)
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    o.stdout
}
fn init() -> tempfile::TempDir {
    let t = tempfile::tempdir().unwrap();
    let p = t.path();
    git(p, &["init", "-qb", "main"]);
    git(p, &["config", "user.name", "t"]);
    git(p, &["config", "user.email", "t@e"]);
    for (n, b) in [
        ("a", "base a\n"),
        ("b", "base b\n"),
        ("clean", "base clean\n"),
        (".gitignore", "ignored\n"),
    ] {
        fs::write(p.join(n), b).unwrap();
    }
    commit(p);
    t
}
fn commit(p: &Path) {
    git(p, &["add", "."]);
    git(p, &["commit", "-qm", "snapshot"]);
}
fn objects(p: &Path) -> Vec<u8> {
    git(p, &["cat-file", "--batch-check", "--batch-all-objects"])
}
fn files(p: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = vec![];
    let mut dirs = vec![p.to_owned()];
    while let Some(d) = dirs.pop() {
        for e in fs::read_dir(d).unwrap() {
            let e = e.unwrap();
            if e.file_name() == ".git" {
                continue;
            }
            let m = fs::symlink_metadata(e.path()).unwrap();
            let rel = e
                .path()
                .strip_prefix(p)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            if m.file_type().is_symlink() {
                out.push((
                    rel,
                    fs::read_link(e.path())
                        .unwrap()
                        .to_string_lossy()
                        .as_bytes()
                        .to_vec(),
                ));
            } else if m.is_dir() {
                out.push((format!("{rel}/"), vec![]));
                dirs.push(e.path());
            } else {
                out.push((rel, fs::read(e.path()).unwrap()));
            }
        }
    }
    out.sort();
    out
}
#[test]
fn p1a_pre_clear_and_bounded_clear_checks_refuse_drift_block_git_and_retain_shelf() {
    for scenario in 0..4 {
        let t = init();
        let p = t.path();
        fs::write(p.join("a"), b"dirty a\n").unwrap();
        if scenario == 1 {
            fs::remove_file(p.join("b")).unwrap();
        }
        if scenario == 3 {
            git(p, &["rm", "--cached", "b"]);
            fs::remove_file(p.join("b")).unwrap();
        }
        let r = RepoContext::discover(p).unwrap();
        let s = ShelfStore::new(&r.git_common_dir);
        let before_index = fs::read(p.join(".git/index")).unwrap();
        let hook = || match scenario {
            0 => fs::write(p.join("clean"), b"new clean edit\n").unwrap(),
            1 => fs::write(p.join("b"), b"recreated\n").unwrap(),
            2 => {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    fs::set_permissions(p.join("a"), fs::Permissions::from_mode(0o755)).unwrap();
                }
                #[cfg(not(unix))]
                fs::write(p.join("a"), b"drift\n").unwrap();
            }
            _ => {
                fs::create_dir(p.join("b")).unwrap();
                fs::write(p.join("b/ignored"), b"obstruction").unwrap();
            }
        };
        let e = s
            .shelve_worktree_with_hooks(
                &r,
                p,
                "main",
                None,
                true,
                ShelfCaptureHooks {
                    before_verify: Some(&hook),
                    after_verify_before_clear: None,
                },
            )
            .unwrap_err();
        assert!(e.to_string().contains("source_changed"), "{e}");
        assert_eq!(fs::read(p.join("a")).unwrap(), b"dirty a\n");
        assert_eq!(fs::read(p.join(".git/index")).unwrap(), before_index);
        assert!(!p.join(".git/index.lock").exists());
        assert!(s.list_shelves().unwrap().is_empty());
        assert!(git(p, &["for-each-ref", "refs/vwt/shelf"]).is_empty());
    }
    let t = init();
    let p = t.path();
    fs::write(p.join("a"), b"dirty a\n").unwrap();
    let r = RepoContext::discover(p).unwrap();
    let s = ShelfStore::new(&r.git_common_dir);
    let index = fs::read(p.join(".git/index")).unwrap();
    let hook = || {
        let out = Command::new("git")
            .current_dir(p)
            .args(["add", "a"])
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert!(String::from_utf8_lossy(&out.stderr).contains("index.lock"));
        fs::write(p.join("a"), b"raw writer drift\n").unwrap();
    };
    let e = s
        .shelve_worktree_with_hooks(
            &r,
            p,
            "main",
            None,
            true,
            ShelfCaptureHooks {
                before_verify: None,
                after_verify_before_clear: Some(&hook),
            },
        )
        .unwrap_err();
    assert!(e.to_string().contains("concurrent_drift_during_clear"));
    assert_eq!(fs::read(p.join("a")).unwrap(), b"raw writer drift\n");
    assert_eq!(fs::read(p.join(".git/index")).unwrap(), index);
    assert!(!p.join(".git/index.lock").exists());
    let shelves = s.list_shelves().unwrap();
    assert_eq!(shelves.len(), 1);
    assert!(e.to_string().contains(&shelves[0].shelf_id));
    git(
        p,
        &[
            "rev-parse",
            &format!("refs/vwt/shelf/{}", shelves[0].shelf_id),
        ],
    );
}
#[test]
fn p1a_restore_preflight_and_late_dest_drift_refuse_without_mutating_worktree_objects_or_shelf() {
    for case in 0..8 {
        let t = init();
        let p = t.path();
        fs::write(p.join("a"), b"shelf staged a\n").unwrap();
        git(p, &["add", "a"]);
        fs::write(p.join("b"), b"shelf working b\n").unwrap();
        fs::create_dir(p.join("dir")).unwrap();
        fs::write(p.join("dir/u"), b"secret untracked\n").unwrap();
        fs::write(p.join("u"), b"secret u\n").unwrap();
        let r = RepoContext::discover(p).unwrap();
        let s = ShelfStore::new(&r.git_common_dir);
        let m = s
            .shelve_worktree(&r, p, "main", None, true)
            .unwrap()
            .unwrap();
        match case {
            0 => {
                fs::write(p.join("clean"), b"dirty index\n").unwrap();
                git(p, &["add", "clean"]);
            }
            1 => (),
            2 => {
                fs::write(p.join("u"), b"destination untracked\n").unwrap();
            }
            3 => {
                fs::write(p.join(".git/info/exclude"), b"u\n").unwrap();
                fs::write(p.join("u"), b"ignored payload\n").unwrap();
            }
            4 => {
                fs::remove_dir(p.join("dir")).unwrap();
                #[cfg(unix)]
                std::os::unix::fs::symlink(".", p.join("dir")).unwrap();
                #[cfg(not(unix))]
                fs::write(p.join("dir"), b"file ancestor").unwrap();
            }
            5 => {
                fs::write(p.join("a"), b"destination staged conflict\n").unwrap();
                commit(p);
            }
            6 => {
                fs::write(p.join("a"), b"destination staged conflict\n").unwrap();
                fs::write(p.join("b"), b"destination working conflict\n").unwrap();
                commit(p);
            }
            _ => {
                let e = &m.untracked_entries[0].entry;
                let h = match e {
                    vibe_wt::ShelfEntryKind::RegularFile { sha256, .. } => sha256,
                    _ => panic!("expected regular blob"),
                };
                fs::write(
                    s.shelves_dir().join(&m.shelf_id).join("blobs").join(h),
                    b"CORRUPT",
                )
                .unwrap();
            }
        }
        let before_objects = objects(p);
        let before_index = fs::read(p.join(".git/index")).unwrap();
        let before_files = files(p);
        let late = || {
            fs::write(p.join("clean"), b"late raw writer\n").unwrap();
        };
        let result = s.unshelve_to_worktree_with_hook(
            &r,
            p,
            &m.shelf_id,
            true,
            if case == 1 { Some(&late) } else { None },
        );
        if case == 7 {
            assert!(result.unwrap_err().to_string().contains("corrupt"));
        } else {
            let outcome = result.unwrap();
            assert!(!outcome.is_applied());
            let expected = match case {
                0 | 1 => ShelfConflictKind::DestinationDirty,
                2 => ShelfConflictKind::UntrackedCollision,
                3 => ShelfConflictKind::IgnoredCollision,
                4 => ShelfConflictKind::TypeCollision,
                5 => ShelfConflictKind::StagedMergeConflict,
                _ => ShelfConflictKind::WorkingApplyConflict,
            };
            assert!(
                outcome.conflicts().iter().any(|c| c.kind == expected),
                "case {case}: {:?}",
                outcome.conflicts()
            );
            if case == 6 {
                assert!(
                    outcome
                        .conflicts()
                        .iter()
                        .any(|c| c.kind == ShelfConflictKind::StagedMergeConflict)
                );
            }
        }
        assert_eq!(objects(p), before_objects);
        assert_eq!(fs::read(p.join(".git/index")).unwrap(), before_index);
        assert!(!p.join(".git/index.lock").exists());
        if case == 1 {
            let mut expected = before_files;
            expected.iter_mut().find(|(n, _)| n == "clean").unwrap().1 =
                b"late raw writer\n".to_vec();
            assert_eq!(files(p), expected);
        } else {
            assert_eq!(files(p), before_files);
        }
        assert!(s.shelves_dir().join(&m.shelf_id).exists());
        git(p, &["rev-parse", &format!("refs/vwt/shelf/{}", m.shelf_id)]);
    }
}

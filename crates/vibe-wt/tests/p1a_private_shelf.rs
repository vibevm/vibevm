use std::{fs, process::Command};
use vibe_wt::{RepoContext, shelf::ShelfStore};

#[test]
fn p1a_step0_shelf_store_roundtrip_outside_git_objects() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("repo");
    fs::create_dir(&root).unwrap();
    assert!(
        Command::new("git")
            .args(["init", "-qb", "main"])
            .current_dir(&root)
            .status()
            .unwrap()
            .success()
    );
    assert!(
        Command::new("git")
            .args([
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@e",
                "commit",
                "--allow-empty",
                "-qm",
                "init",
            ])
            .current_dir(&root)
            .status()
            .unwrap()
            .success()
    );
    fs::write(
        root.join(".env.local"),
        b"TOP_SECRET_TOKEN=never-in-git-objects\n",
    )
    .unwrap();
    let repo = RepoContext::discover(&root).unwrap();
    let store = ShelfStore::new(&repo.git_common_dir);
    let manifest = store
        .shelve_worktree(&repo, &root, "main", Some("wt0"), true)
        .unwrap()
        .expect("dirty untracked file must produce a shelf");
    assert!(!root.join(".env.local").exists());
    let objects = Command::new("git")
        .args(["cat-file", "--batch-check", "--batch-all-objects"])
        .current_dir(&root)
        .output()
        .unwrap();
    for line in String::from_utf8_lossy(&objects.stdout).lines() {
        let oid = line.split_whitespace().next().unwrap();
        let body = Command::new("git")
            .args(["cat-file", "-p", oid])
            .current_dir(&root)
            .output()
            .unwrap();
        assert!(!String::from_utf8_lossy(&body.stdout).contains("never-in-git-objects"));
    }
    let outcome = store
        .unshelve_to_worktree(&repo, &root, &manifest.shelf_id, true)
        .unwrap();
    assert!(outcome.is_applied());
    assert_eq!(
        fs::read(root.join(".env.local")).unwrap(),
        b"TOP_SECRET_TOKEN=never-in-git-objects\n"
    );
}

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
use std::path::Path;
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
    git(t.path(), &["init", "-qb", "main"]);
    git(t.path(), &["config", "user.name", "t"]);
    git(t.path(), &["config", "user.email", "t@e"]);
    t
}
fn commit(p: &Path) {
    git(p, &["add", "."]);
    git(p, &["commit", "-qm", "snapshot"]);
}
fn write(p: &Path, n: &str, b: &str) {
    fs::create_dir_all(p.join(n).parent().unwrap()).unwrap();
    fs::write(p.join(n), b).unwrap();
}
fn objects(p: &Path) -> Vec<u8> {
    git(p, &["cat-file", "--batch-check", "--batch-all-objects"])
}
fn secret_absent(p: &Path, needle: &str) {
    for r in String::from_utf8(objects(p)).unwrap().lines() {
        let b = git(p, &["cat-file", "-p", r.split_whitespace().next().unwrap()]);
        assert!(
            !String::from_utf8_lossy(&b).contains(needle),
            "leaked {needle}"
        );
    }
}
#[test]
fn p1a_preserves_distinct_staged_working_rm_cached_untracked_modes_symlinks_caches_and_gc_pin() {
    let t = init();
    let p = t.path();
    for (n, b) in [
        ("src/lib.rs", "v1\n"),
        ("staged_only.txt", "old\n"),
        ("obsolete.txt", "old\n"),
        ("keep_local.txt", "base\n"),
        ("scripts/run.sh", "echo base\n"),
        (".gitignore", "target/\n"),
    ] {
        write(p, n, b);
    }
    commit(p);
    write(p, "src/lib.rs", "v2\n");
    write(p, "staged_only.txt", "staged\n");
    git(p, &["add", "src/lib.rs", "staged_only.txt"]);
    write(p, "src/lib.rs", "v3_WORKING_SECRET\n");
    fs::remove_file(p.join("obsolete.txt")).unwrap();
    git(p, &["rm", "--cached", "keep_local.txt"]);
    write(p, "keep_local.txt", "UNTRACKED_REPLACEMENT\n");
    write(p, ".env.local", "PRIVATE_SECRET\n");
    write(p, "target/artifact.bin", "cache\n");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(p.join("scripts/run.sh"), fs::Permissions::from_mode(0o755)).unwrap();
        std::os::unix::fs::symlink("src/lib.rs", p.join("relative-link")).unwrap();
    }
    let before_status = git(p, &["status", "--porcelain=v1", "-z"]);
    let before_staged = git(p, &["diff", "--cached", "--binary"]);
    let before_working = git(p, &["diff", "--binary"]);
    let before_oids = objects(p);
    let r = RepoContext::discover(p).unwrap();
    let s = ShelfStore::new(&r.git_common_dir);
    let m = s
        .shelve_worktree(&r, p, "main", Some("wt0"), true)
        .unwrap()
        .unwrap();
    assert_eq!(objects(p), before_oids);
    assert!(git(p, &["status", "--porcelain=v1", "-z"]).is_empty());
    assert_eq!(fs::read(p.join("keep_local.txt")).unwrap(), b"base\n");
    assert_eq!(fs::read(p.join("target/artifact.bin")).unwrap(), b"cache\n");
    for secret in [
        "v3_WORKING_SECRET",
        "PRIVATE_SECRET",
        "UNTRACKED_REPLACEMENT",
    ] {
        secret_absent(p, secret);
    }
    git(p, &["checkout", "--orphan", "orphan"]);
    git(p, &["rm", "-rf", "."]);
    git(p, &["commit", "--allow-empty", "-qm", "orphan"]);
    git(p, &["branch", "-D", "main"]);
    git(p, &["reflog", "expire", "--expire=now", "--all"]);
    git(p, &["gc", "--prune=now"]);
    git(p, &["cat-file", "-e", &m.base_oid]);
    git(p, &["checkout", "--detach", &m.base_oid]);
    assert!(
        s.unshelve_to_worktree(&r, p, &m.shelf_id, true)
            .unwrap()
            .is_applied()
    );
    assert_eq!(git(p, &["status", "--porcelain=v1", "-z"]), before_status);
    assert_eq!(git(p, &["diff", "--cached", "--binary"]), before_staged);
    assert_eq!(git(p, &["diff", "--binary"]), before_working);
    assert_eq!(fs::read(p.join(".env.local")).unwrap(), b"PRIVATE_SECRET\n");
    assert_eq!(
        fs::read(p.join("keep_local.txt")).unwrap(),
        b"UNTRACKED_REPLACEMENT\n"
    );
    #[cfg(unix)]
    assert_eq!(
        fs::read_link(p.join("relative-link")).unwrap(),
        Path::new("src/lib.rs")
    );
    assert!(s.list_shelves().unwrap().is_empty());
    for secret in [
        "v3_WORKING_SECRET",
        "PRIVATE_SECRET",
        "UNTRACKED_REPLACEMENT",
    ] {
        secret_absent(p, secret);
    }
    for staged_only in [true, false] {
        let t = init();
        let p = t.path();
        write(p, "a", "base\n");
        commit(p);
        write(p, "a", "new\n");
        if staged_only {
            git(p, &["add", "a"]);
        }
        let r = RepoContext::discover(p).unwrap();
        let s = ShelfStore::new(&r.git_common_dir);
        let status = git(p, &["status", "--porcelain=v1", "-z"]);
        let m = s
            .shelve_worktree(&r, p, "main", None, true)
            .unwrap()
            .unwrap();
        assert_eq!(m.working_entries.is_empty(), staged_only);
        assert_eq!(m.staged_entries.is_empty(), !staged_only);
        assert!(
            s.unshelve_to_worktree(&r, p, &m.shelf_id, true)
                .unwrap()
                .is_applied()
        );
        assert_eq!(git(p, &["status", "--porcelain=v1", "-z"]), status);
    }
}
#[test]
fn p1a_clean_moved_head_three_way_merges_working_edit_without_overwriting_destination_or_leaking_objects()
 {
    for staged_change in [true, false] {
        let t = init();
        let p = t.path();
        let base = (1..=12).map(|i| format!("line {i}\n")).collect::<String>();
        write(p, "shared.txt", &base);
        write(p, "staged.txt", "base\n");
        commit(p);
        if staged_change {
            write(p, "staged.txt", "staged\n");
            git(p, &["add", "staged.txt"]);
        }
        write(
            p,
            "shared.txt",
            &base.replace("line 10\n", "WORKING_SECRET_10\n"),
        );
        let r = RepoContext::discover(p).unwrap();
        let s = ShelfStore::new(&r.git_common_dir);
        let m = s
            .shelve_worktree(&r, p, "main", None, true)
            .unwrap()
            .unwrap();
        write(
            p,
            "shared.txt",
            &base.replace("line 1\n", "destination 1\n"),
        );
        commit(p);
        assert!(
            s.unshelve_to_worktree(&r, p, &m.shelf_id, true)
                .unwrap()
                .is_applied()
        );
        assert_eq!(
            fs::read_to_string(p.join("shared.txt")).unwrap(),
            base.replace("line 1\n", "destination 1\n")
                .replace("line 10\n", "WORKING_SECRET_10\n")
        );
        assert_eq!(
            String::from_utf8(git(p, &["show", ":shared.txt"])).unwrap(),
            base.replace("line 1\n", "destination 1\n")
        );
        assert_eq!(
            git(p, &["show", ":staged.txt"]),
            if staged_change {
                b"staged\n".as_slice()
            } else {
                b"base\n".as_slice()
            }
        );
        secret_absent(p, "WORKING_SECRET_10");
    }
}

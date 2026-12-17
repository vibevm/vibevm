specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use vibe_wt::git_client::*;
fn git(p: &Path, args: &[&str]) -> Vec<u8> {
    let mut c = Command::new("git");
    for k in vibe_wt::git::INHERITED_GIT_PATH_VARS {
        c.env_remove(k);
    }
    let o = c
        .current_dir(p)
        .args(["--no-optional-locks", "--literal-pathspecs"])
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
fn put(p: &Path, name: &str, data: impl AsRef<[u8]>) {
    fs::write(p.join(name), data).unwrap();
}
fn repo() -> tempfile::TempDir {
    let t = tempfile::tempdir().unwrap();
    for args in [
        vec!["init", "-qb", "main"],
        vec!["config", "user.name", "Test"],
        vec!["config", "user.email", "test@example.test"],
        vec!["config", "core.autocrlf", "false"],
    ] {
        git(t.path(), &args);
    }
    t
}
fn base(p: &Path) {
    git(p, &["add", "-A"]);
    git(p, &["commit", "--allow-empty", "-qm", "base"]);
}
fn whole(paths: &[&str]) -> (SelectionSet, Vec<String>) {
    let paths = paths.iter().map(|p| (*p).into()).collect::<Vec<_>>();
    let mut s = SelectionSet::default();
    s.select_all(&paths);
    (s, paths)
}
fn hunk(s: &mut SelectionSet, p: &str, n: usize) {
    s.select_hunk(
        p,
        HunkSelection {
            hunk_index: n,
            lines: None,
        },
    );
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
fn run(p: &Path, args: &[&str]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_vwt"));
    for k in vibe_wt::git::INHERITED_GIT_PATH_VARS {
        cmd.env_remove(k);
    }
    cmd.current_dir(p)
        .args(args)
        .env("VWT_PLAIN", "1")
        .output()
        .unwrap()
}
fn cli(p: &Path, args: &[&str]) -> String {
    let o = run(p, args);
    assert!(
        o.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8(o.stdout).unwrap()
}
fn commit(p: &Path, s: &SelectionSet, paths: &[String]) {
    commit_selected_changes_ext(p, s, paths, &SelectiveCommitOptions::new("selected")).unwrap();
}
fn rollback(p: &Path, s: &SelectionSet, paths: &[String]) {
    rollback_selected_changes(p, s, paths, &Default::default()).unwrap();
}
#[test]
fn g2b_wave2_byte_matrix_multi_hunk_lines_noeol_and_crlf() {
    let t = repo();
    let p = t.path();
    put(p, "multi", b"a\nb\nc\nd\ne\nf\ng\nh\ni\nj\n");
    base(p);
    let work = b"A\nb\nc\nd\nE\nf\ng\nh\ni\nJ\n";
    put(p, "multi", work);
    let (mut s, paths) = whole(&["multi"]);
    hunk(&mut s, "multi", 0);
    hunk(&mut s, "multi", 2);
    commit(p, &s, &paths);
    assert_eq!(
        git(p, &["show", "HEAD:multi"]),
        b"A\nb\nc\nd\ne\nf\ng\nh\ni\nJ\n"
    );
    assert_eq!(fs::read(p.join("multi")).unwrap(), work);
    cli(p, &["undo"]);
    rollback(p, &s, &paths);
    assert_eq!(
        fs::read(p.join("multi")).unwrap(),
        b"a\nb\nc\nd\nE\nf\ng\nh\ni\nj\n"
    );
    cli(p, &["undo"]);
    assert_eq!(fs::read(p.join("multi")).unwrap(), work);
    // A single added line inside each BOF/EOF replacement hunk.
    for (n, committed, reverted) in [
        (
            0,
            b"a\nA\nb\nc\nd\ne\nf\ng\nh\ni\nj\n".as_slice(),
            b"b\nc\nd\nE\nf\ng\nh\ni\nJ\n".as_slice(),
        ),
        (
            2,
            b"a\nb\nc\nd\ne\nf\ng\nh\ni\nj\nJ\n".as_slice(),
            b"A\nb\nc\nd\nE\nf\ng\nh\ni\n".as_slice(),
        ),
    ] {
        let mut s = SelectionSet::default();
        s.select_hunk(
            "multi",
            HunkSelection {
                hunk_index: n,
                lines: Some(vec![LineRange { start: 1, end: 1 }]),
            },
        );
        commit(p, &s, &paths);
        assert_eq!(git(p, &["show", "HEAD:multi"]), committed);
        assert_eq!(fs::read(p.join("multi")).unwrap(), work);
        cli(p, &["undo"]);
        rollback(p, &s, &paths);
        assert_eq!(fs::read(p.join("multi")).unwrap(), reverted);
        cli(p, &["undo"]);
        assert_eq!(fs::read(p.join("multi")).unwrap(), work);
    }
    for (old, work) in [
        (b"a\nb".as_slice(), b"a\nB".as_slice()),
        (b"a\nb".as_slice(), b"a\nb\nextra".as_slice()),
        (b"a\r\nb\r\nc\r\n".as_slice(), b"A\r\nb\r\nc\r\n".as_slice()),
    ] {
        let t = repo();
        let p = t.path();
        put(p, "f", old);
        base(p);
        put(p, "f", work);
        let (mut s, paths) = whole(&["f"]);
        hunk(&mut s, "f", 0);
        commit(p, &s, &paths);
        assert_eq!(git(p, &["show", "HEAD:f"]), work);
        assert_eq!(fs::read(p.join("f")).unwrap(), work);
        cli(p, &["undo"]);
        rollback(p, &s, &paths);
        assert_eq!(fs::read(p.join("f")).unwrap(), old);
        cli(p, &["undo"]);
        assert_eq!(fs::read(p.join("f")).unwrap(), work);
    }
}
#[test]
fn g2b_wave2_rename_binary_and_mode_matrix() {
    let t = repo();
    let p = t.path();
    put(p, "old", b"a\nb\nc\nd\ne\nf\ng\n");
    put(p, "binary", b"old\0binary");
    put(p, "mode", b"script\n");
    base(p);
    git(p, &["mv", "old", "new"]);
    let work = b"A\nb\nc\nd\ne\nf\nG\n";
    put(p, "new", work);
    let (mut s, paths) = whole(&["new"]);
    hunk(&mut s, "new", 0);
    let index = git(p, &["ls-files", "--stage"]);
    commit(p, &s, &paths);
    assert_eq!(git(p, &["show", "HEAD:new"]), b"A\nb\nc\nd\ne\nf\ng\n");
    assert!(git(p, &["ls-tree", "HEAD", "--", "old"]).is_empty());
    assert_eq!(fs::read(p.join("new")).unwrap(), work);
    cli(p, &["undo"]);
    git(p, &["add", "-A"]);
    let (s, paths) = whole(&["new"]);
    rollback(p, &s, &paths);
    assert_eq!(fs::read(p.join("old")).unwrap(), b"a\nb\nc\nd\ne\nf\ng\n");
    assert!(!p.join("new").exists());
    cli(p, &["undo"]);
    assert!(!p.join("old").exists());
    assert_eq!(fs::read(p.join("new")).unwrap(), work);
    assert_ne!(git(p, &["ls-files", "--stage"]), index); // git add staged the edited rename.
    put(p, "binary", b"new\0binary");
    let (s, paths) = whole(&["binary"]);
    commit(p, &s, &paths);
    assert_eq!(git(p, &["show", "HEAD:binary"]), b"new\0binary");
    put(p, "binary", b"next\0binary");
    let mut partial = s.clone();
    hunk(&mut partial, "binary", 0);
    assert!(
        commit_selected_changes_ext(p, &partial, &paths, &SelectiveCommitOptions::new("reject"))
            .is_err()
    );
    assert!(rollback_selected_changes(p, &partial, &paths, &Default::default()).is_err());
    rollback(p, &s, &paths);
    assert_eq!(fs::read(p.join("binary")).unwrap(), b"new\0binary");
    cli(p, &["undo"]);
    assert_eq!(fs::read(p.join("binary")).unwrap(), b"next\0binary");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let (s, paths) = whole(&["mode"]);
        for (next, previous) in [(0o755, 0o644), (0o644, 0o755)] {
            fs::set_permissions(p.join("mode"), fs::Permissions::from_mode(next)).unwrap();
            rollback(p, &s, &paths);
            assert_eq!(
                fs::metadata(p.join("mode")).unwrap().permissions().mode() & 0o777,
                previous
            );
            cli(p, &["undo"]);
            assert_eq!(
                fs::metadata(p.join("mode")).unwrap().permissions().mode() & 0o777,
                next
            );
            commit(p, &s, &paths);
            assert!(
                String::from_utf8(git(p, &["ls-tree", "HEAD", "mode"]))
                    .unwrap()
                    .starts_with(&format!("100{next:o}"))
            );
        }
    }
}
#[test]
fn g2b_wave2_real_submodule_and_rejected_hook_matrix() {
    let t = repo();
    let p = t.path();
    put(p, "f", b"base\n");
    base(p);
    let sub = repo();
    put(sub.path(), "file", b"first");
    base(sub.path());
    git(
        p,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            sub.path().to_str().unwrap(),
            "sub",
        ],
    );
    base(p);
    let sp = p.join("sub");
    git(&sp, &["config", "user.name", "Test"]);
    git(&sp, &["config", "user.email", "test@example.test"]);
    put(&sp, "file", b"second");
    base(&sp);
    let (s, paths) = whole(&["sub"]);
    commit(p, &s, &paths);
    let row = String::from_utf8(git(p, &["ls-tree", "HEAD", "sub"])).unwrap();
    assert!(row.starts_with("160000"));
    assert!(
        row.contains(
            String::from_utf8(git(&sp, &["rev-parse", "HEAD"]))
                .unwrap()
                .trim()
        )
    );
    put(&sp, "file", b"third");
    base(&sp);
    let mut partial = s.clone();
    hunk(&mut partial, "sub", 0);
    assert!(
        commit_selected_changes_ext(p, &partial, &paths, &SelectiveCommitOptions::new("reject"))
            .is_err()
    );
    for selection in [&s, &partial] {
        assert!(rollback_selected_changes(p, selection, &paths, &Default::default()).is_err());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let hook = p.join(".git/hooks/pre-commit");
        fs::write(&hook, b"#!/bin/sh\necho deliberate-rejection >&2\nexit 1\n").unwrap();
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
        put(p, "f", b"changed\n");
        let head = git(p, &["rev-parse", "HEAD"]);
        let index = fs::read(p.join(".git/index")).unwrap();
        let work = fs::read(p.join("f")).unwrap();
        let (s, paths) = whole(&["f"]);
        let e = commit_selected_changes_ext(p, &s, &paths, &SelectiveCommitOptions::new("reject"))
            .unwrap_err();
        assert!(e.to_string().contains("deliberate-rejection"));
        assert_eq!(git(p, &["rev-parse", "HEAD"]), head);
        assert_eq!(fs::read(p.join(".git/index")).unwrap(), index);
        assert_eq!(fs::read(p.join("f")).unwrap(), work);
    }
}
#[test]
fn g2b_wave2_amend_child_checkout_invariants_and_undo() {
    use vibe_wt::family::{BranchHome, BranchRecord, FamilyStore, ForkConfidence};
    let t = repo();
    let p = t.path();
    put(p, "f", b"base");
    base(p);
    let head = String::from_utf8(git(p, &["rev-parse", "HEAD"]))
        .unwrap()
        .trim()
        .to_owned();
    let c = p.join(".git");
    let mut doc = FamilyStore::new(&c).read().unwrap();
    doc.revision = 1;
    for (name, parent) in [("main", None), ("child", Some("refs/heads/main"))] {
        let full_ref = format!("refs/heads/{name}");
        doc.branches.insert(
            full_ref.clone(),
            BranchRecord {
                full_ref,
                name: name.into(),
                last_tip: Some(head.clone()),
                logical_parent: parent.map(str::to_owned),
                merge_target: None,
                fork_frontier: vec![head.clone()],
                fork_confidence: ForkConfidence::Recorded,
                home: BranchHome::Shelved,
                shelf_id: None,
                remote_cache: None,
                updated_at_ms: 0,
            },
        );
    }
    fs::create_dir_all(c.join("vwt")).unwrap();
    fs::write(c.join("vwt/family.json"), serde_json::to_vec(&doc).unwrap()).unwrap();
    let child = tempfile::tempdir().unwrap();
    let cp = child.path().join("checkout");
    git(p, &["worktree", "add", "-b", "child", cp.to_str().unwrap()]);
    put(&cp, "f", b"child dirty");
    let before = metadata(&cp);
    let child_head = git(&cp, &["rev-parse", "HEAD"]);
    assert!(
        !run(p, &["commit", "--amend", "-m", "amended"])
            .status
            .success()
    );
    cli(
        p,
        &["commit", "--amend", "--allow-child-impact", "-m", "amended"],
    );
    assert_eq!(
        FamilyStore::new(&c).read().unwrap().branches["refs/heads/child"].fork_confidence,
        ForkConfidence::Rewritten
    );
    assert_eq!(metadata(&cp), before);
    assert_eq!(git(&cp, &["rev-parse", "HEAD"]), child_head);
    git(p, &["fsck"]);
    cli(p, &["undo"]);
    assert_eq!(
        String::from_utf8(git(p, &["rev-parse", "HEAD"]))
            .unwrap()
            .trim(),
        head
    );
    assert_eq!(metadata(&cp), before);
    assert_eq!(git(&cp, &["rev-parse", "HEAD"]), child_head);
    git(p, &["fsck"]);
}

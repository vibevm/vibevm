#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

use vibe_wt::cli::{CommitArgs, RollbackArgs};
use vibe_wt::git_client::{
    SelectiveRollbackOptions, SelectiveRollbackReport, rollback_selected_changes,
};

#[test]
fn g2b_frozen_rollback_and_cli_exports_exist() {
    let opts = SelectiveRollbackOptions::default();
    assert!(!opts.dry_run);
    let _ = (
        std::any::type_name::<SelectiveRollbackReport>(),
        std::any::type_name::<CommitArgs>(),
        std::any::type_name::<RollbackArgs>(),
        rollback_selected_changes as fn(&_, &_, &_, &_) -> _,
    );
}

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use vibe_wt::{git_client::*, ops_journal::list_entries, ops_trash::list_rollback_snapshots};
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
#[test]
fn g2b_rollback_whole_partial_rename_untracked_and_vwt_undo_roundtrip() {
    let t = repo();
    let p = t.path();
    let c = p.join(".git");
    put(p, "f", b"a\nb\nc\nd\ne\nf\ng\n");
    put(p, "other", b"base");
    put(p, "old", b"rename\n");
    base(p);
    put(p, "f", b"A\nb\nc\nd\ne\nf\nG\n");
    put(p, "other", b"staged");
    git(p, &["add", "other", "f"]);
    put(p, "f", b"A\nb\nc\nd\ne\nf\nGG\n");
    let (mut s, paths) = whole(&["f"]);
    hunk(&mut s, "f", 0);
    let before = metadata(p);
    let index = git(p, &["ls-files", "--stage"]);
    let preview =
        rollback_selected_changes(p, &s, &paths, &SelectiveRollbackOptions { dry_run: true })
            .unwrap();
    assert!(preview.rollback_id.is_none());
    assert_eq!(metadata(p), before);
    let r = rollback_selected_changes(p, &s, &paths, &Default::default()).unwrap();
    assert_eq!(fs::read(p.join("f")).unwrap(), b"a\nb\nc\nd\ne\nf\nGG\n");
    assert_eq!(git(p, &["show", ":other"]), b"staged");
    let entry = list_entries(&c).unwrap().pop().unwrap();
    assert_eq!(entry.verb, vibe_wt::ops_journal::JournalVerb::Rollback);
    assert!(entry.undoable);
    let before_undo = metadata(p);
    cli(p, &["undo", "--dry-run"]);
    assert_eq!(metadata(p), before_undo);
    // Replaying the pre-stamp journal simulates a crash between restore and stamp.
    let journal = c.join("vwt/ops-journal.jsonl");
    let unstamped = fs::read(&journal).unwrap();
    cli(p, &["undo"]);
    assert_eq!(fs::read(p.join("f")).unwrap(), b"A\nb\nc\nd\ne\nf\nGG\n");
    assert_eq!(git(p, &["ls-files", "--stage"]), index);
    assert!(
        c.join("vwt/trash/rollbacks")
            .join(r.rollback_id.unwrap())
            .exists()
    );
    fs::write(&journal, unstamped).unwrap();
    cli(p, &["undo"]);
    assert_eq!(git(p, &["ls-files", "--stage"]), index);
    git(p, &["mv", "old", "new"]);
    put(p, "outside", b"untracked\0bytes");
    let index = git(p, &["ls-files", "--stage"]);
    let (s, paths) = whole(&["f", "new", "outside"]);
    rollback_selected_changes(p, &s, &paths, &Default::default()).unwrap();
    assert_eq!(fs::read(p.join("f")).unwrap(), b"a\nb\nc\nd\ne\nf\ng\n");
    assert!(p.join("old").exists());
    assert!(!p.join("new").exists());
    assert!(!p.join("outside").exists());
    cli(p, &["undo"]);
    assert!(!p.join("old").exists());
    assert_eq!(fs::read(p.join("new")).unwrap(), b"rename\n");
    assert_eq!(fs::read(p.join("outside")).unwrap(), b"untracked\0bytes");
    assert_eq!(git(p, &["ls-files", "--stage"]), index);
}
#[test]
fn g2b_recovery_boundaries_preserve_inverse_and_retire_compensated_journal() {
    for fp in [
        RollbackFailpoint::AfterWorktreeBeforeJournal,
        RollbackFailpoint::AfterJournalBeforeRename,
        RollbackFailpoint::FailJournalRetirement,
        RollbackFailpoint::AfterRenameBeforeSync,
    ] {
        let t = repo();
        let p = t.path();
        let c = p.join(".git");
        put(p, "a", b"base a");
        put(p, "b", b"base b");
        base(p);
        let head = git(p, &["rev-parse", "HEAD"]);
        put(p, "a", b"prior commit");
        cli(p, &["commit", "--paths", "a", "-m", "prior"]);
        let prior = list_entries(&c).unwrap().pop().unwrap().op_id;
        put(p, "a", b"work a");
        put(p, "b", b"work b");
        git(p, &["add", "b"]);
        let index = git(p, &["ls-files", "--stage"]);
        let (s, paths) = whole(&["a", "b"]);
        let e = rollback_selected_changes_with_failpoint(p, &s, &paths, &Default::default(), fp)
            .unwrap_err();
        assert!(!c.join("index.lock").exists());
        let recovery = matches!(
            fp,
            RollbackFailpoint::FailJournalRetirement | RollbackFailpoint::AfterRenameBeforeSync
        );
        assert_eq!(
            matches!(&e, vibe_wt::WtError::InvalidInput { field, .. } if field == "rollback_recovery_required"),
            recovery,
            "{e}"
        );
        if recovery {
            let snapshots = list_rollback_snapshots(&c).unwrap();
            assert_eq!(snapshots.len(), 1);
            let entries = list_entries(&c).unwrap();
            let last = entries.last().unwrap();
            assert!(e.to_string().contains(&snapshots[0].rollback_id));
            assert!(e.to_string().contains(&last.op_id));
            assert_eq!(last.verb, vibe_wt::ops_journal::JournalVerb::Rollback);
            if fp == RollbackFailpoint::AfterRenameBeforeSync {
                assert_eq!(fs::read(p.join("a")).unwrap(), b"prior commit");
                assert_eq!(git(p, &["show", ":b"]), b"base b");
                assert!(e.to_string().contains("sync_dir"));
            }
            cli(p, &["undo"]);
        } else {
            assert!(list_rollback_snapshots(&c).unwrap().is_empty());
            let entries = list_entries(&c).unwrap();
            assert_eq!(entries.len(), 1);
            assert_eq!(entries[0].op_id, prior);
        }
        assert_eq!(fs::read(p.join("a")).unwrap(), b"work a");
        assert_eq!(fs::read(p.join("b")).unwrap(), b"work b");
        assert_eq!(git(p, &["ls-files", "--stage"]), index);
        if !recovery {
            let refused = run(p, &["undo"]);
            assert!(!refused.status.success());
            assert!(String::from_utf8_lossy(&refused.stderr).contains("index drifted"));
            assert_eq!(git(p, &["ls-files", "--stage"]), index);
            git(p, &["reset", "HEAD", "--", "b"]);
            cli(p, &["undo"]);
            assert_eq!(git(p, &["rev-parse", "HEAD"]), head);
        }
    }
}
#[test]
fn g2b_cli_commit_and_rollback_dry_run_live_json_and_undo() {
    let t = repo();
    let p = t.path();
    put(p, "f", b"a\nb\nc\nd\ne\nf\ng\n");
    put(p, "other", b"base");
    base(p);
    put(p, "f", b"A\nb\nc\nd\ne\nf\nG\n");
    let before = metadata(p);
    assert!(
        cli(p, &["commit", "--dry-run", "--hunks", "f:0", "-m", "part"])
            .contains("Would commit 1 file")
    );
    let json: serde_json::Value = serde_json::from_str(&cli(
        p,
        &[
            "--json",
            "commit",
            "--dry-run",
            "--hunks",
            "f:0",
            "-m",
            "part",
        ],
    ))
    .unwrap();
    assert_eq!(json["dry_run"], true);
    assert_eq!(metadata(p), before);
    cli(p, &["commit", "--hunks", "f:0", "-m", "part"]);
    assert_eq!(git(p, &["show", "HEAD:f"]), b"A\nb\nc\nd\ne\nf\ng\n");
    assert_eq!(fs::read(p.join("f")).unwrap(), b"A\nb\nc\nd\ne\nf\nG\n");
    cli(p, &["changelist", "create", "Named", "--activate"]);
    put(p, "other", b"listed");
    let before = metadata(p);
    cli(
        p,
        &["commit", "--dry-run", "--changelist", "Named", "-m", "list"],
    );
    assert_eq!(metadata(p), before);
    cli(p, &["commit", "--changelist", "Named", "-m", "list"]);
    assert_eq!(git(p, &["show", "HEAD:other"]), b"listed");
    let head = git(p, &["rev-parse", "HEAD"]);
    cli(
        p,
        &["commit", "--amend", "--allow-child-impact", "-m", "amended"],
    );
    cli(p, &["undo"]);
    assert_eq!(git(p, &["rev-parse", "HEAD"]), head);
    put(p, "f", b"again\nb\nc\nd\ne\nf\nG\n");
    let work = fs::read(p.join("f")).unwrap();
    let before = metadata(p);
    assert!(cli(p, &["rollback", "--dry-run", "--hunks", "f:0"]).contains("(1 of 2 hunks)"));
    let j: serde_json::Value = serde_json::from_str(&cli(
        p,
        &["--json", "rollback", "--dry-run", "--hunks", "f:0"],
    ))
    .unwrap();
    assert_eq!(j["dry_run"], true);
    assert_eq!(metadata(p), before);
    let j: serde_json::Value =
        serde_json::from_str(&cli(p, &["--json", "rollback", "--hunks", "f:0"])).unwrap();
    assert!(j["rollback_id"].is_string());
    cli(p, &["undo"]);
    assert_eq!(fs::read(p.join("f")).unwrap(), work);
    for args in [
        vec!["rollback"],
        vec!["commit", "-m", "no selector"],
        vec!["rollback", "--paths", "unknown"],
        vec!["rollback", "--hunks", "f:0:2-1"],
        vec!["rollback", "--hunks", "bad:f:0"],
        vec!["rollback", "--changelist", "unknown"],
    ] {
        assert!(!run(p, &args).status.success());
    }
    assert!(cli(p, &["--quiet", "rollback", "--paths", "f"]).is_empty());
    cli(p, &["undo"]);
}

#[test]
fn g2d_registered_family_partial_commit_and_undo_keep_short_head_cursor() {
    use vibe_wt::family::FamilyStore;
    let t = repo();
    let p = t.path();
    let original = b"a\nb\nc\nd\ne\nf\ng\n";
    let working = b"A\nb\nc\nd\ne\nf\nG\n";
    put(p, "f", original);
    base(p);
    cli(
        p,
        &["switch", "-c", "feat/fam", "--base", "main", "--no-cd"],
    );
    let listing = String::from_utf8(git(p, &["worktree", "list", "--porcelain"])).unwrap();
    let linked = listing
        .split("\n\n")
        .find(|entry| entry.lines().any(|l| l == "branch refs/heads/feat/fam"))
        .unwrap()
        .lines()
        .find_map(|l| l.strip_prefix("worktree "))
        .unwrap();
    let linked = Path::new(linked);
    assert_ne!(linked, p);
    let head = git(linked, &["rev-parse", "HEAD"]);
    put(linked, "f", working);
    cli(
        linked,
        &["commit", "--hunks", "f:0", "-m", "family partial"],
    );
    assert_eq!(git(linked, &["show", "HEAD:f"]), b"A\nb\nc\nd\ne\nf\ng\n");
    assert_eq!(fs::read(linked.join("f")).unwrap(), working);
    let store = FamilyStore::new(&p.join(".git"));
    let check = |oid: Vec<u8>| {
        let doc = store.read().unwrap();
        let place = doc
            .places
            .values()
            .find(|place| Path::new(&place.path) == linked)
            .unwrap();
        let cursor = place.head_cursor.as_ref().unwrap();
        assert_eq!(cursor.attached_branch.as_deref(), Some("feat/fam"));
        assert_eq!(
            cursor.head_oid.as_deref(),
            Some(String::from_utf8(oid).unwrap().trim())
        );
    };
    check(git(linked, &["rev-parse", "HEAD"]));
    cli(linked, &["undo"]);
    assert_eq!(git(linked, &["rev-parse", "HEAD"]), head);
    assert_eq!(git(linked, &["show", "HEAD:f"]), original);
    assert_eq!(fs::read(linked.join("f")).unwrap(), working);
    check(head);
    git(
        p,
        &["worktree", "remove", "--force", linked.to_str().unwrap()],
    );
}

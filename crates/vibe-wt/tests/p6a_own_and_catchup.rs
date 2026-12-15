specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

use vibe_wt::ops_subtree::{
    SubtreeCatchUpOptions, SubtreeReplayOutcome, SubtreeStrategy, abort_subtree_own,
    continue_subtree_own, run_subtree_move_with_catch_up,
};

#[test]
fn p6a1_own_strategy_and_catch_up_exports_exist() {
    let _ = (
        SubtreeStrategy::Own,
        std::any::type_name::<SubtreeCatchUpOptions>(),
        std::any::type_name::<SubtreeReplayOutcome>(),
        run_subtree_move_with_catch_up as fn(_, _, _) -> _,
        continue_subtree_own as fn(_, _) -> _,
        abort_subtree_own as fn(_, _) -> _,
    );
}

#[path = "p5b_copy_move_cli.rs"]
mod fixture;
use fixture::{Fixture, git};
use std::{fs, path::Path};
use vibe_wt::{family::*, ops_journal::*, ops_subtree::*, *};

fn mov(f: &Fixture) -> SubtreeCatchUpOptions {
    let mut base = f.mov();
    base.strategy = SubtreeStrategy::Own;
    SubtreeCatchUpOptions {
        base,
        catch_up: false,
    }
}
fn undo(f: &Fixture) {
    run_undo(&f.main, &WtEnv::empty(), &UndoOptions::default()).unwrap();
}
fn session(f: &Fixture) -> std::path::PathBuf {
    f.common.join("vwt/journal/subtree-own-session.json")
}
fn read_session(f: &Fixture) -> serde_json::Value {
    serde_json::from_slice(&fs::read(session(f)).unwrap()).unwrap()
}
fn interrupt(f: &Fixture, at: &str) {
    let mut v = read_session(f);
    v["interrupt_at"] = at.into();
    fs::write(session(f), serde_json::to_vec(&v).unwrap()).unwrap();
}
fn dirty(p: &Path) {
    fs::write(p.join("owned"), "staged\n").unwrap();
    git(p, &["add", "owned"]);
    fs::write(p.join("owned"), "working\n").unwrap();
    fs::write(p.join("loose"), "untracked\n").unwrap();
}
fn assert_dirty(p: &Path) {
    assert_eq!(git(p, &["show", ":owned"]), "staged");
    assert_eq!(fs::read(p.join("owned")).unwrap(), b"working\n");
    assert_eq!(fs::read(p.join("loose")).unwrap(), b"untracked\n");
}
fn diverge(f: &Fixture) {
    fs::write(f.main.join("destination"), "main-only\n").unwrap();
    git(&f.main, &["add", "."]);
    git(&f.main, &["commit", "-m", "diverge"]);
}
fn siblings(two_conflicts: bool) -> Fixture {
    let mut f = Fixture::new();
    let c = f.before.branches.get_mut("refs/heads/C").unwrap();
    c.logical_parent = Some("refs/heads/A".into());
    c.merge_target = c.logical_parent.clone();
    fs::write(f.c.join("value"), "C conflict\n").unwrap();
    git(&f.c, &["commit", "-am", "conflict C"]);
    if two_conflicts {
        fs::write(f.b.join("value"), "B conflict\n").unwrap();
        git(&f.b, &["commit", "-am", "conflict B"]);
    }
    fs::write(f.main.join("value"), "main conflict\n").unwrap();
    git(&f.main, &["commit", "-am", "conflict main"]);
    for (name, p) in [("B", &f.b), ("C", &f.c), ("main", &f.main)] {
        f.before
            .branches
            .get_mut(&local_branch_ref(name))
            .unwrap()
            .last_tip = Some(git(p, &["rev-parse", "HEAD"]));
    }
    f.before.sync_legacy_nodes();
    fs::write(
        f.common.join("vwt/family.json"),
        serde_json::to_vec(&f.before).unwrap(),
    )
    .unwrap();
    f
}
fn sibling_opts(f: &Fixture) -> SubtreeCatchUpOptions {
    let mut o = mov(f);
    o.base.by = SubtreeBy::Place;
    o
}
fn halted(out: SubtreeReplayOutcome) -> SubtreeOwnConflictReport {
    match out {
        SubtreeReplayOutcome::HaltedOnConflict(r) => r,
        x => panic!("expected conflict: {x:?}"),
    }
}
fn resolve(r: &SubtreeOwnConflictReport) {
    for e in &r.conflicts {
        fs::write(r.halted_worktree.join(&e.rel_path), "resolved\n").unwrap();
    }
}
#[test]
fn p6a1_copy_and_move_own_replays_parent_and_child_and_single_undo() {
    for copy in [false, true] {
        let f = Fixture::new();
        diverge(&f);
        let before = f.doc();
        if copy {
            let mut o = f.copy();
            o.strategy = SubtreeStrategy::Own;
            let r = run_subtree_copy(&f.main, &WtEnv::empty(), &o).unwrap();
            assert_eq!(r.copied.len(), 2);
            assert_eq!(
                git(&f.main, &["rev-parse", "C-copy^"]),
                git(&f.main, &["rev-parse", "B-copy"])
            );
        } else {
            let out = run_subtree_move_with_catch_up(&f.main, &WtEnv::empty(), &mov(&f)).unwrap();
            assert!(matches!(out, SubtreeReplayOutcome::Completed(_)));
            assert_eq!(
                git(&f.main, &["rev-parse", "C^"]),
                git(&f.main, &["rev-parse", "B"])
            );
            assert_eq!(fs::read(f.b.join("destination")).unwrap(), b"main-only\n");
        }
        assert_eq!(list_entries(&f.common).unwrap().len(), 1);
        f.doc().validate().unwrap();
        verify_family_invariants(&RepoContext::discover(&f.main).unwrap(), &[]).unwrap();
        undo(&f);
        for b in ["refs/heads/B", "refs/heads/C"] {
            assert_eq!(
                git(&f.main, &["rev-parse", b]),
                *before.branches[b].last_tip.as_ref().unwrap()
            );
            assert_eq!(
                f.doc().branches[b].fork_frontier,
                before.branches[b].fork_frontier
            );
            assert_eq!(
                f.doc().branches[b].fork_confidence,
                before.branches[b].fork_confidence
            );
        }
    }
}
#[test]
fn p6a1_move_catch_up_dirty_worktree_undo_and_drift_refusal() {
    for drift in [false, true] {
        let f = Fixture::new();
        diverge(&f);
        dirty(&f.b);
        let before = git(&f.b, &["rev-parse", "HEAD"]);
        let mut o = mov(&f);
        o.catch_up = true;
        o.base.strategy = SubtreeStrategy::AsIs;
        run_subtree_move_with_catch_up(&f.main, &WtEnv::empty(), &o).unwrap();
        assert_dirty(&f.b);
        if drift {
            fs::write(f.b.join("owned"), "new edit\n").unwrap();
            let e = run_undo(&f.main, &WtEnv::empty(), &UndoOptions::default()).unwrap_err();
            assert!(e.to_string().contains("drift"), "{e}");
            assert_eq!(fs::read(f.b.join("owned")).unwrap(), b"new edit\n");
            assert!(
                read_pending_subtree_undo_readonly(&f.common)
                    .unwrap()
                    .is_none()
            );
        } else {
            undo(&f);
            assert_dirty(&f.b);
            assert_eq!(git(&f.b, &["rev-parse", "HEAD"]), before);
        }
    }
}
#[test]
fn p6a1_conflict_halts_branch_and_descendants_siblings_complete_continue_and_undo() {
    let mut f = siblings(false);
    let c_tip = git(&f.c, &["rev-parse", "HEAD"]);
    git(&f.main, &["branch", "D", "C"]);
    let mut child = f.before.branches["refs/heads/C"].clone();
    child.name = "D".into();
    child.full_ref = local_branch_ref("D");
    child.logical_parent = Some(local_branch_ref("C"));
    child.merge_target = child.logical_parent.clone();
    child.fork_frontier = vec![c_tip];
    child.home = BranchHome::Shelved;
    f.before.branches.insert(child.full_ref.clone(), child);
    f.before.sync_legacy_nodes();
    fs::write(
        f.common.join("vwt/family.json"),
        serde_json::to_vec(&f.before).unwrap(),
    )
    .unwrap();
    let mut o = sibling_opts(&f);
    o.base.include_dependents = true;
    let r = halted(run_subtree_move_with_catch_up(&f.main, &WtEnv::empty(), &o).unwrap());
    assert!(r.completed_branches.contains(&"B".into()));
    assert!(r.skipped_descendants.contains(&"D".into()));
    let set = git_client::ConflictSet::inspect(
        &RepoContext::discover(&f.main).unwrap(),
        &r.halted_worktree,
    )
    .unwrap();
    assert_eq!(
        set.in_progress,
        Some(git_client::ConflictOpKind::CherryPick)
    );
    assert!(set.entries.iter().any(|e| e.has_markers));
    let json = serde_json::to_value(&r).unwrap();
    assert!(json["conflicts"][0]["marker_lines"].is_array());
    assert!(
        continue_subtree_own(&f.main, &WtEnv::empty())
            .unwrap_err()
            .to_string()
            .contains("conflict markers remain")
    );
    resolve(&r);
    assert!(matches!(
        continue_subtree_own(&f.main, &WtEnv::empty()).unwrap(),
        SubtreeReplayOutcome::Completed(_)
    ));
    undo(&f);
    for b in ["B", "C", "D"] {
        assert_eq!(
            git(&f.main, &["rev-parse", b]),
            *f.before.branches[&local_branch_ref(b)]
                .last_tip
                .as_ref()
                .unwrap()
        );
    }
}
#[test]
fn p6a1_dirty_sibling_completes_later_sibling_conflicts_abort_restores_all() {
    let f = siblings(false);
    dirty(&f.b);
    let r = halted(
        run_subtree_move_with_catch_up(&f.main, &WtEnv::empty(), &sibling_opts(&f)).unwrap(),
    );
    assert!(r.completed_branches.contains(&"B".into()));
    abort_subtree_own(&f.main, &WtEnv::empty()).unwrap();
    assert_dirty(&f.b);
    assert!(!session(&f).exists());
    for b in ["B", "C"] {
        assert_eq!(
            git(&f.main, &["rev-parse", b]),
            *f.before.branches[&local_branch_ref(b)]
                .last_tip
                .as_ref()
                .unwrap()
        );
    }
}
#[test]
fn p6a1_two_conflicting_siblings_queued_and_merge_commit_conflict_witness() {
    let f = siblings(true);
    let first = halted(
        run_subtree_move_with_catch_up(&f.main, &WtEnv::empty(), &sibling_opts(&f)).unwrap(),
    );
    assert_eq!(
        read_session(&f)["queued_conflicts"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    resolve(&first);
    let second = halted(continue_subtree_own(&f.main, &WtEnv::empty()).unwrap());
    assert_ne!(first.halted_branch, second.halted_branch);
    resolve(&second);
    assert!(matches!(
        continue_subtree_own(&f.main, &WtEnv::empty()).unwrap(),
        SubtreeReplayOutcome::Completed(_)
    ));
    undo(&f);
    let f = siblings(false);
    // Replace C with a merge whose first-parent delta carries the conflict.
    let before = git(&f.c, &["rev-parse", "HEAD^"]);
    let tree = git(&f.c, &["rev-parse", "HEAD^{tree}"]);
    let other = git(&f.main, &["rev-parse", "A"]);
    let merge = git(
        &f.main,
        &[
            "commit-tree",
            &tree,
            "-p",
            &before,
            "-p",
            &other,
            "-m",
            "merge delta",
        ],
    );
    git(&f.c, &["reset", "--hard", &merge]);
    let r = halted(
        run_subtree_move_with_catch_up(&f.main, &WtEnv::empty(), &sibling_opts(&f)).unwrap(),
    );
    assert_eq!(
        git(&r.halted_worktree, &["rev-parse", "CHERRY_PICK_HEAD"]),
        merge
    );
    resolve(&r);
    continue_subtree_own(&f.main, &WtEnv::empty()).unwrap();
    undo(&f);
}
#[test]
fn p6a1_zero_gc_protects_session_backups_and_post_append_entry_and_malformed_refusal() {
    let f = siblings(false);
    let r = halted(
        run_subtree_move_with_catch_up(&f.main, &WtEnv::empty(), &sibling_opts(&f)).unwrap(),
    );
    let s = read_session(&f);
    let repo = RepoContext::discover(&f.main).unwrap();
    gc_expired_history(&repo, 0, false).unwrap();
    for b in s["backup_refs"].as_array().unwrap() {
        assert!(!git(&f.main, &["rev-parse", b.as_str().unwrap()]).is_empty());
    }
    interrupt(&f, "after-journal-append");
    resolve(&r);
    assert!(continue_subtree_own(&f.main, &WtEnv::empty()).is_err());
    assert_eq!(
        gc_expired_history(&repo, 0, false)
            .unwrap()
            .expired_journal_entries,
        0
    );
    assert_eq!(list_entries(&f.common).unwrap().len(), 1);
    continue_subtree_own(&f.main, &WtEnv::empty()).unwrap();
    fs::write(session(&f), b"malformed").unwrap();
    assert!(run_subtree_move(&f.main, &WtEnv::empty(), &f.mov()).is_err());
    assert!(gc_expired_history(&repo, 0, false).is_err());
}
#[test]
fn p6a1_resumable_partial_abort_committed_cleanup_and_interrupted_dirty_undo() {
    let f = siblings(false);
    dirty(&f.b);
    halted(run_subtree_move_with_catch_up(&f.main, &WtEnv::empty(), &sibling_opts(&f)).unwrap());
    interrupt(&f, "after-abort-branch");
    assert!(abort_subtree_own(&f.main, &WtEnv::empty()).is_err());
    assert_dirty(&f.b);
    abort_subtree_own(&f.main, &WtEnv::empty()).unwrap();
    assert_dirty(&f.b);
    assert!(!session(&f).exists());
    for at in ["after-journal-append", "after-shelf-drop"] {
        let f = siblings(false);
        dirty(&f.b);
        let r = halted(
            run_subtree_move_with_catch_up(&f.main, &WtEnv::empty(), &sibling_opts(&f)).unwrap(),
        );
        interrupt(&f, at);
        resolve(&r);
        assert!(continue_subtree_own(&f.main, &WtEnv::empty()).is_err());
        let tip = git(&f.b, &["rev-parse", "HEAD"]);
        assert!(abort_subtree_own(&f.main, &WtEnv::empty()).is_err());
        assert_eq!(git(&f.b, &["rev-parse", "HEAD"]), tip);
        continue_subtree_own(&f.main, &WtEnv::empty()).unwrap();
        assert_dirty(&f.b);
        assert_eq!(list_entries(&f.common).unwrap().len(), 1);
        assert!(!session(&f).exists());
    }
    for fp in [
        SubtreeUndoFailpoint::AfterDirtyCaptureClear,
        SubtreeUndoFailpoint::AfterDirtyRefRewind,
    ] {
        let f = Fixture::new();
        diverge(&f);
        dirty(&f.b);
        let old = git(&f.b, &["rev-parse", "HEAD"]);
        run_subtree_move_with_catch_up(&f.main, &WtEnv::empty(), &mov(&f)).unwrap();
        assert!(
            run_undo_with_subtree_failpoint(&f.main, &WtEnv::empty(), UndoOptions::default(), fp)
                .is_err()
        );
        undo(&f);
        assert_dirty(&f.b);
        assert_eq!(git(&f.b, &["rev-parse", "HEAD"]), old);
        assert!(
            read_pending_subtree_undo_readonly(&f.common)
                .unwrap()
                .is_none()
        );
    }
}
#[test]
fn p6a1_cli_rich_output_singular_plural_and_descriptive_undo_summary() {
    let f = Fixture::new();
    let cli = |args: &[&str]| {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_vwt"))
            .args(["-C", f.main.to_str().unwrap()])
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    };
    let out = cli(&[
        "move",
        "C",
        "--to",
        "main",
        "--by",
        "branch",
        "--strategy",
        "accumulate",
        "--dry-run",
    ]);
    assert!(out.contains("1 branch, 1 commit"), "{out}");
    assert!(out.contains("Branches: C"));
    assert!(out.ends_with("Nothing was changed (dry run)\n"));
    let out = cli(&[
        "move",
        "B",
        "--to",
        "main",
        "--by",
        "branch",
        "--strategy",
        "accumulate",
    ]);
    assert!(
        out.contains("Moved B onto main (accumulate): 2 branches, 2 commits rewritten"),
        "{out}"
    );
    assert!(out.contains("Undo: vwt undo"));
    assert!(cli(&["undo", "--list"]).contains("moved B onto main (accumulate)"));
    assert!(cli(&["undo"]).contains("Undid: moved B onto main (accumulate)"));
}

#[test]
fn own_dry_run_is_zero_write_and_copy_conflicts_use_separate_temporary_checkout() {
    let f = Fixture::new();
    let mut o = mov(&f);
    o.base.dry_run = true;
    let before = fixture::snapshot(&f.common);
    run_subtree_move_with_catch_up(&f.main, &WtEnv::empty(), &o).unwrap();
    assert_eq!(fixture::snapshot(&f.common), before);
    let mut copy = f.copy();
    copy.strategy = SubtreeStrategy::Own;
    copy.dry_run = true;
    run_subtree_copy_own_outcome(&f.main, &WtEnv::empty(), &copy).unwrap();
    assert_eq!(fixture::snapshot(&f.common), before);
    o.catch_up = true;
    o.base.strategy = SubtreeStrategy::Accumulate;
    assert!(matches!(
        run_subtree_move_with_catch_up(&f.main, &WtEnv::empty(), &o),
        Err(WtError::InvalidInput { .. })
    ));
    let f = siblings(true);
    let mut copy = f.copy();
    copy.by = SubtreeBy::Place;
    copy.strategy = SubtreeStrategy::Own;
    let r = halted(run_subtree_copy_own_outcome(&f.main, &WtEnv::empty(), &copy).unwrap());
    assert!(r.halted_worktree.starts_with(f.common.join("vwt/tmp")));
    assert!(git(&f.b, &["status", "--porcelain"]).is_empty());
    resolve(&r);
    let next = halted(continue_subtree_own(&f.main, &WtEnv::empty()).unwrap());
    assert_ne!(next.halted_worktree, r.halted_worktree);
    assert!(!r.halted_worktree.exists());
    resolve(&next);
    assert!(matches!(
        continue_subtree_own(&f.main, &WtEnv::empty()).unwrap(),
        SubtreeReplayOutcome::CopyCompleted(_)
    ));
    assert!(!next.halted_worktree.exists());
    undo(&f);
}

#[test]
#[cfg(unix)]
fn own_copy_materializes_tracked_parent_links() {
    let f = Fixture::new();
    f.links(true);
    let mut o = f.copy();
    o.strategy = SubtreeStrategy::Own;
    let r = run_subtree_copy(&f.main, &WtEnv::empty(), &o).unwrap();
    let b = &r.copied[0];
    let p = b.worktree_path.as_ref().unwrap();
    assert_eq!(b.materialized_symlinks.len(), 2);
    for name in ["absolute", "relative"] {
        let path = p.join("ignored/sub").join(name);
        assert!(fs::symlink_metadata(&path).unwrap().is_file());
        assert_eq!(fs::read(path).unwrap(), b"base\n");
    }
    for e in &r.copied {
        git(e.worktree_path.as_ref().unwrap(), &["reset", "--hard"]);
    }
    undo(&f);
}

#[test]
fn catch_up_cli_and_resumed_session_label_move_and_both_undo_outputs() {
    for resume in [false, true] {
        let f = if resume {
            siblings(false)
        } else {
            Fixture::new()
        };
        let cli = |args: &[&str]| {
            let out = std::process::Command::new(env!("CARGO_BIN_EXE_vwt"))
                .args(["-C", f.main.to_str().unwrap()])
                .args(args)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8(out.stdout).unwrap()
        };
        let out = if resume {
            let mut o = sibling_opts(&f);
            o.catch_up = true;
            let r = halted(run_subtree_move_with_catch_up(&f.main, &WtEnv::empty(), &o).unwrap());
            assert_eq!(read_session(&f)["catch_up"], true);
            resolve(&r);
            cli(&["move", "--continue"])
        } else {
            diverge(&f);
            cli(&[
                "move",
                "C",
                "--to",
                "main",
                "--by",
                "branch",
                "--strategy",
                "own",
                "--catch-up",
            ])
        };
        assert!(out.contains("(own, catch-up):"), "{out}");
        if !resume {
            assert!(
                out.contains("Moved C onto main (own, catch-up): 1 branch, 1 commit rewritten"),
                "{out}"
            );
        }
        let entries = list_entries(&f.common).unwrap();
        assert!(entries[0].summary.ends_with("(own, catch-up)"));
        let listed = cli(&["undo", "--list"]);
        assert!(listed.contains("(own, catch-up)"), "{listed}");
        let undone = cli(&["undo"]);
        assert!(
            undone.contains("Undid: moved ") && undone.contains("(own, catch-up)"),
            "{undone}"
        );
    }
}

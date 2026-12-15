specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
#[path = "p5b_copy_move_cli.rs"]
mod support;
use SubtreeOpFailpoint as F;
use std::fs;
use support::{Fixture, git};
use vibe_wt::{RepoContext, WtEnv, ops_journal::*, ops_subtree::*};
fn marker(f: &Fixture) -> PendingSubtreeOpMarker {
    read_pending_subtree_op_readonly(&f.common)
        .unwrap()
        .unwrap()
}
fn recover(f: &Fixture) -> vibe_wt::WtResult<Option<String>> {
    recover_pending_subtree_op(&f.main, &WtEnv::empty())
}
#[cfg(unix)]
fn original_links(f: &Fixture) {
    assert_eq!(
        fs::read_link(f.b.join("ignored/sub/absolute")).unwrap(),
        f.a.join("value")
    );
    assert_eq!(
        fs::read_link(f.b.join("ignored/sub/relative")).unwrap(),
        std::path::Path::new("../../../a/value")
    );
    assert!(
        fs::read_dir(f.b.join("ignored/sub")).unwrap().all(|e| !e
            .unwrap()
            .file_name()
            .to_string_lossy()
            .contains("stage"))
    );
}
#[test]
#[cfg(unix)]
fn partial_symlink_and_forward_phase_rollback() {
    for fp in [
        F::AfterFirstSymlinkReplaced,
        F::AfterSymlinkUnlinkBeforeRename,
        F::BeforeFamilyPublish,
        F::BeforeJournalRecord,
    ] {
        let f = Fixture::new();
        f.links(false);
        assert!(run_subtree_move_with_failpoint(&f.main, &WtEnv::empty(), &f.mov(), fp).is_err());
        original_links(&f);
        f.assert_rollback();
    }
    let f = Fixture::new();
    let mut o = f.mov();
    o.strategy = SubtreeStrategy::Accumulate;
    assert!(
        run_subtree_move_with_failpoint(&f.main, &WtEnv::empty(), &o, F::AfterFirstMoveRefCas)
            .is_err()
    );
    f.assert_rollback();
    let f = Fixture::new();
    assert!(
        run_subtree_copy_with_failpoint(
            &f.main,
            &WtEnv::empty(),
            &f.copy(),
            F::AfterFirstCopyWorktree
        )
        .is_err()
    );
    f.assert_rollback();
}
#[test]
fn durable_append_is_protected_from_zero_retention_gc() {
    let f = Fixture::new();
    let mut o = f.mov();
    o.strategy = SubtreeStrategy::Accumulate;
    let r = run_subtree_move_with_failpoint(
        &f.main,
        &WtEnv::empty(),
        &o,
        F::AfterJournalAppendRunZeroGcThenReturnErr,
    )
    .unwrap();
    let entries = list_entries(&f.common).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(Some(&entries[0].op_id), r.journal_op_id.as_ref());
    for b in &r.backup_refs {
        assert!(!git(&f.main, &["rev-parse", b]).is_empty());
    }
    assert!(recover(&f).unwrap().is_none());
    assert_ne!(
        git(&f.b, &["rev-parse", "HEAD"]),
        f.before.branches["refs/heads/B"].last_tip.clone().unwrap()
    );
}
#[test]
fn unknown_probe_retains_intent_and_never_rolls_back() {
    let f = Fixture::new();
    let mut o = f.mov();
    o.strategy = SubtreeStrategy::Accumulate;
    assert!(
        run_subtree_move_with_failpoint(
            &f.main,
            &WtEnv::empty(),
            &o,
            F::AfterJournalAppendCorruptProbeUnknown
        )
        .is_err()
    );
    let m = marker(&f);
    assert!(m.unresolved_reason.is_some());
    let after = git(&f.b, &["rev-parse", "HEAD"]);
    assert_ne!(
        after,
        f.before.branches["refs/heads/B"].last_tip.clone().unwrap()
    );
    assert!(recover(&f).is_err());
    assert_eq!(marker(&f).op_id, m.op_id);
    assert!(gc_expired_history(&RepoContext::discover(&f.main).unwrap(), 0, false).is_err());
    for b in &m.backup_refs {
        git(&f.main, &["rev-parse", b]);
    }
    assert_eq!(git(&f.b, &["rev-parse", "HEAD"]), after);
    let p = f.common.join("vwt/ops-journal.jsonl");
    let bytes = fs::read(&p).unwrap();
    fs::write(&p, &bytes[..bytes.len() - 7]).unwrap();
    assert!(recover(&f).unwrap().is_some());
    assert!(recover(&f).unwrap().is_none());
}
#[test]
#[cfg(unix)]
fn cold_restart_reconciles_unpersisted_transitions_and_partial_rollback() {
    for fp in [
        F::CrashAfterMoveRefCasBeforeMarkerPersist,
        F::CrashAfterSymlinkUnlinkBeforeRenameLeaveOnDisk,
        F::CrashAfterFamilyPublishBeforeMarkerPersist,
        F::FailBeforeJournalAndFailRollbackOnce,
        F::FailRollbackAfterFamilyRestore,
        F::FailRollbackAfterFirstRefRestore,
    ] {
        let f = Fixture::new();
        f.links(false);
        let mut o = f.mov();
        o.strategy = SubtreeStrategy::Accumulate;
        assert!(run_subtree_move_with_failpoint(&f.main, &WtEnv::empty(), &o, fp).is_err());
        let m = marker(&f);
        assert!(!m.refs.is_empty());
        let revision = f.doc().revision;
        gc_expired_history(&RepoContext::discover(&f.main).unwrap(), 0, false).unwrap();
        for b in &m.backup_refs {
            git(&f.main, &["rev-parse", b]);
        }
        assert!(run_subtree_move(&f.main, &WtEnv::empty(), &o).is_err());
        assert_eq!(marker(&f).op_id, m.op_id);
        recover(&f).unwrap();
        original_links(&f);
        f.assert_rollback();
        assert!(f.doc().revision >= revision);
        assert!(recover(&f).unwrap().is_none());
    }
}
#[test]
#[cfg(unix)]
fn cold_symlink_recovery_refuses_content_or_ancestor_replacement() {
    for mode in [0, 1, 2] {
        let f = Fixture::new();
        f.links(false);
        assert!(
            run_subtree_move_with_failpoint(
                &f.main,
                &WtEnv::empty(),
                &f.mov(),
                F::CrashAfterSymlinkUnlinkBeforeRenameLeaveOnDisk
            )
            .is_err()
        );
        let m = marker(&f);
        let s = &m.symlinks[0];
        let dst = s.wt_root.join(&s.rel_path);
        let external = f._tmp.path().join("external");
        fs::create_dir(&external).unwrap();
        if mode == 0 {
            fs::write(&dst, b"third party").unwrap();
        } else if mode == 1 {
            fs::create_dir(&dst).unwrap();
            fs::write(dst.join("keep"), b"third party").unwrap();
        } else {
            let parent = dst.parent().unwrap();
            fs::rename(parent, parent.with_extension("saved")).unwrap();
            fs::write(external.join("keep"), b"outside").unwrap();
            std::os::unix::fs::symlink(&external, parent).unwrap();
        }
        assert!(recover(&f).is_err());
        assert_eq!(marker(&f).op_id, m.op_id);
        if mode == 0 {
            assert_eq!(fs::read(&dst).unwrap(), b"third party");
        }
        if mode == 1 {
            assert_eq!(fs::read(dst.join("keep")).unwrap(), b"third party");
        }
        if mode == 2 {
            assert_eq!(fs::read(external.join("keep")).unwrap(), b"outside");
        }
    }
}
#[test]
#[cfg(unix)]
fn copy_cold_retry_never_resurrects_removed_checkout_and_refuses_replacements() {
    for mode in [0, 1, 2, 3] {
        let f = Fixture::new();
        std::os::unix::fs::symlink(f.a.join("value"), f.c.join("parent-link")).unwrap();
        let mut o = f.copy();
        o.with_uncommitted = true;
        let fp = if mode == 3 {
            F::FailRollbackAfterFirstRefRestore
        } else {
            F::FailCopyRollbackAfterWorktreeRemove
        };
        assert!(run_subtree_copy_with_failpoint(&f.main, &WtEnv::empty(), &o, fp).is_err());
        let m = marker(&f);
        let w = m.worktrees.last().unwrap();
        assert!(fs::symlink_metadata(&w.path).is_err());
        if mode == 1 || mode == 3 {
            if mode == 3 {
                git(
                    &f.main,
                    &[
                        "update-ref",
                        &format!("refs/heads/{}", w.branch),
                        &m.refs.last().unwrap().after_oid,
                    ],
                );
            }
            git(
                &f.main,
                &["worktree", "add", w.path.to_str().unwrap(), &w.branch],
            );
        } else if mode == 2 {
            std::os::unix::fs::symlink("missing-destination", &w.path).unwrap();
        }
        if mode == 0 {
            recover(&f).unwrap();
            f.assert_rollback();
            assert!(recover(&f).unwrap().is_none());
            assert!(fs::symlink_metadata(&w.path).is_err());
            assert!(
                vibe_wt::slots::SlotAllocator::new(&f.common, "main", 100)
                    .list()
                    .unwrap()
                    .is_empty()
            );
        } else {
            let refs = git(&f.main, &["show-ref"]);
            assert!(recover(&f).is_err());
            assert_eq!(marker(&f).op_id, m.op_id);
            assert_eq!(git(&f.main, &["show-ref"]), refs);
            assert!(fs::symlink_metadata(&w.path).is_ok());
        }
        assert_eq!(
            fs::read_link(f.c.join("parent-link")).unwrap(),
            f.a.join("value")
        );
    }
}
#[test]
fn preflight_racer_cannot_overwrite_another_marker() {
    let f = Fixture::new();
    let main = f.main.clone();
    let o = f.mov();
    let racer = std::thread::spawn(move || {
        run_subtree_move_with_failpoint(
            &main,
            &WtEnv::empty(),
            &o,
            F::PauseAfterPreflightBeforeLease,
        )
    });
    let start = std::time::Instant::now();
    while !f.common.join("subtree-preflight-ready").exists() {
        assert!(start.elapsed().as_secs() < 10);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(
        run_subtree_move_with_failpoint(
            &f.main,
            &WtEnv::empty(),
            &f.mov(),
            F::FailBeforeJournalAndFailRollbackOnce
        )
        .is_err()
    );
    let m = marker(&f);
    fs::write(f.common.join("subtree-preflight-resume"), b"resume").unwrap();
    assert!(racer.join().unwrap().is_err());
    assert_eq!(marker(&f), m);
    recover(&f).unwrap();
    f.assert_rollback();
}

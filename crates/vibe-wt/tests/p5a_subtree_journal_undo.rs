specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

use vibe_wt::ops_journal::{
    JournalVerb, SubtreeBranchMoveUndo, SubtreePlaceEdgeUndo, SubtreeUndoPayload,
};

#[test]
fn p5a2_subtree_journal_exports_exist() {
    let _ = (
        JournalVerb::SubtreeCopy,
        JournalVerb::SubtreeMove,
        std::any::type_name::<SubtreeUndoPayload>(),
        std::any::type_name::<SubtreeBranchMoveUndo>(),
        std::any::type_name::<SubtreePlaceEdgeUndo>(),
    );
}

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use vibe_wt::{family::*, ops_journal::*, slots::SlotAllocator, *};

fn git(p: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(p)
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
    String::from_utf8(out.stdout).unwrap().trim().into()
}
fn snapshot(p: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(p: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for item in fs::read_dir(p).unwrap() {
            let p = item.unwrap().path();
            if p.is_dir() {
                walk(&p, out);
            } else {
                out.insert(p.clone(), fs::read(p).unwrap());
            }
        }
    }
    let mut result = BTreeMap::new();
    walk(p, &mut result);
    result
}
struct Fixture {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    wt: PathBuf,
    common: PathBuf,
    before: String,
    after: String,
    id: String,
    place: String,
    slot: u32,
}
impl Fixture {
    fn new(moving: bool) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("main");
        fs::create_dir(&root).unwrap();
        git(&root, &["init", "-b", "main"]);
        git(&root, &["config", "user.name", "Test"]);
        git(&root, &["config", "user.email", "test@example.org"]);
        fs::write(root.join("tracked"), "before\n").unwrap();
        fs::write(root.join(".gitignore"), ".env*\nnotes/\ntarget/\n").unwrap();
        git(&root, &["add", "."]);
        git(&root, &["commit", "-m", "base"]);
        let before = git(&root, &["rev-parse", "HEAD"]);
        let wt = tmp.path().join("linked");
        git(&root, &["worktree", "add", "-b", "b", wt.to_str().unwrap()]);
        git(&root, &["branch", "c"]);
        let mut after = before.clone();
        if moving {
            fs::write(wt.join("tracked"), "after\n").unwrap();
            git(&wt, &["commit", "-am", "rewrite"]);
            after = git(&wt, &["rev-parse", "HEAD"]);
        }
        let common = root.join(".git");
        let alloc = SlotAllocator::new(&common, "test", 100);
        let slot = alloc
            .allocate(&wt, "b", false, &[root.clone(), wt.clone()])
            .unwrap()
            .slot;
        let store = FamilyStore::new(&common);
        let mut doc = overlay_live_inventory(&store).unwrap();
        let place = doc
            .places
            .values()
            .find(|p| Path::new(&p.path) == wt)
            .unwrap()
            .id
            .clone();
        let payload = if moving {
            // A physical edge and both branch lineages change independently.
            doc.places.get_mut(&place).unwrap().parent_place = None;
            let moved_branches = ["b", "c"]
                .into_iter()
                .map(|name| {
                    let b = doc.branches.get_mut(&local_branch_ref(name)).unwrap();
                    b.logical_parent = Some(local_branch_ref("main"));
                    b.merge_target = Some(local_branch_ref("main"));
                    b.fork_frontier = vec![after.clone()];
                    SubtreeBranchMoveUndo {
                        branch: name.into(),
                        before_oid: before.clone(),
                        after_oid: if name == "b" {
                            after.clone()
                        } else {
                            before.clone()
                        },
                        backup_ref: None,
                        before_logical_parent: None,
                        before_merge_target: None,
                        before_fork_frontier: vec![before.clone()],
                        before_fork_confidence: None,
                        restored_dirty_fingerprint: None,
                        worktree_path: (name == "b").then(|| wt.clone()),
                    }
                })
                .collect();
            SubtreeUndoPayload::Move {
                target_branch: "main".into(),
                strategy: "rebase".into(),
                moved_branches,
                moved_places: vec![SubtreePlaceEdgeUndo {
                    place_id: place.clone(),
                    before_parent_place: Some("wt0".into()),
                    after_parent_place: None,
                }],
            }
        } else {
            SubtreeUndoPayload::Copy {
                target_branch: "main".into(),
                strategy: "commits".into(),
                copied: vec![
                    SubtreeCopiedBranchUndo {
                        branch: "c".into(),
                        created_oid: before.clone(),
                        worktree_path: None,
                        place_id: None,
                        slot: None,
                    },
                    SubtreeCopiedBranchUndo {
                        branch: "b".into(),
                        created_oid: before.clone(),
                        worktree_path: Some(wt.clone()),
                        place_id: Some(place.clone()),
                        slot: Some(slot),
                    },
                ],
            }
        };
        doc.sync_legacy_nodes();
        doc.revision = 1;
        doc.validate().unwrap();
        fs::write(
            common.join("vwt/family.json"),
            serde_json::to_vec_pretty(&doc).unwrap(),
        )
        .unwrap();
        let id = record_subtree_journal(
            &common,
            if moving {
                JournalVerb::SubtreeMove
            } else {
                JournalVerb::SubtreeCopy
            },
            "subtree".into(),
            payload,
            vec![],
            None,
        )
        .unwrap();
        Self {
            _tmp: tmp,
            root,
            wt,
            common,
            before,
            after,
            id,
            place,
            slot,
        }
    }
    fn undo(&self, explicit: bool, dry_run: bool) -> WtResult<UndoReport> {
        run_undo(
            &self.root,
            &WtEnv::empty(),
            &UndoOptions {
                op_id: explicit.then(|| self.id.clone()),
                dry_run,
                list: false,
            },
        )
    }
    fn fail(&self, fp: SubtreeUndoFailpoint) {
        let e = run_undo_with_subtree_failpoint(
            &self.root,
            &WtEnv::empty(),
            UndoOptions::default(),
            fp,
        )
        .unwrap_err();
        assert!(e.to_string().contains("interrupted at"), "{fp:?}: {e}");
        assert!(
            read_pending_subtree_undo_readonly(&self.common)
                .unwrap()
                .is_some()
        );
    }
    fn drift(&self, branch: &str) {
        let tree = git(
            &self.root,
            &["rev-parse", &format!("{}^{{tree}}", self.after)],
        );
        let oid = git(
            &self.root,
            &["commit-tree", &tree, "-p", &self.before, "-m", "drift"],
        );
        git(&self.root, &["update-ref", &local_branch_ref(branch), &oid]);
    }
    fn assert_done(&self, moving: bool) {
        assert!(
            read_pending_subtree_undo_readonly(&self.common)
                .unwrap()
                .is_none()
        );
        let entries = list_entries(&self.common).unwrap();
        assert!(
            entries
                .iter()
                .find(|e| e.op_id == self.id)
                .unwrap()
                .undone_at_ms
                .is_some()
        );
        let doc = FamilyStore::new(&self.common).read().unwrap();
        doc.validate().unwrap();
        if moving {
            for b in ["b", "c"] {
                assert_eq!(git(&self.root, &["rev-parse", b]), self.before);
                let b = &doc.branches[&local_branch_ref(b)];
                assert_eq!(b.logical_parent, None);
                assert_eq!(b.merge_target, None);
                assert_eq!(b.fork_frontier, vec![self.before.clone()]);
            }
            assert_eq!(doc.places[&self.place].parent_place.as_deref(), Some("wt0"));
            assert_eq!(
                fs::read_to_string(self.wt.join("tracked")).unwrap(),
                "before\n"
            );
            assert!(git(&self.wt, &["status", "--porcelain"]).is_empty());
        } else {
            assert!(!self.wt.exists());
            for b in ["b", "c"] {
                assert!(!doc.branches.contains_key(&local_branch_ref(b)));
                assert!(git(&self.root, &["for-each-ref", &local_branch_ref(b)]).is_empty());
            }
            assert!(!doc.places.contains_key(&self.place));
            assert!(
                SlotAllocator::new(&self.common, "test", 100)
                    .list()
                    .unwrap()
                    .is_empty()
            );
        }
    }
}

#[test]
fn p5a2_undo_subtree_copy_removes_copied_branches_and_worktrees_and_refuses_dirty_or_ignored_or_new_commit()
 {
    let f = Fixture::new(false);
    let before = snapshot(f._tmp.path());
    f.undo(false, true).unwrap();
    assert_eq!(before, snapshot(f._tmp.path()), "dry-run wrote files");
    f.drift("c");
    assert!(f.undo(false, false).is_err());
    git(&f.root, &["update-ref", "refs/heads/c", &f.before]);
    for (name, contents) in [
        ("tracked", "dirty\n"),
        ("untracked", "notes"),
        (".env.local", "secret"),
    ] {
        fs::write(f.wt.join(name), contents).unwrap();
        assert!(f.undo(false, false).is_err(), "did not refuse {name}");
        assert!(
            read_pending_subtree_undo_readonly(&f.common)
                .unwrap()
                .is_none()
        );
        if name == "tracked" {
            git(&f.wt, &["restore", "tracked"]);
        } else {
            fs::remove_file(f.wt.join(name)).unwrap();
        }
    }
    f.undo(false, false).unwrap();
    f.assert_done(false);
}

#[test]
fn p5a2_undo_subtree_move_rewinds_accumulated_refs_restores_family_edges_and_refuses_new_commits() {
    let f = Fixture::new(true);
    let before = snapshot(f._tmp.path());
    f.undo(false, true).unwrap();
    assert_eq!(before, snapshot(f._tmp.path()));
    f.drift("b");
    assert!(f.undo(false, false).is_err());
    git(&f.root, &["update-ref", "refs/heads/b", &f.after]);
    f.undo(false, false).unwrap();
    f.assert_done(true);
}

#[test]
fn p5a2_interrupted_copy_and_move_undo_resumes_cleanly_across_all_phases_and_refuses_drift() {
    use SubtreeUndoFailpoint::*;
    for fp in [
        AfterWorktreeRemoveBeforePersist,
        AfterWorktreeRemoveBeforeSlotRelease,
        AfterFirstCopyDeletion,
        BeforeFamilyPublish,
        BeforeJournalStamp,
        AfterJournalStampBeforeMarkerPersist,
        AfterMarkerPersistBeforeClear,
    ] {
        for explicit in [false, true] {
            let f = Fixture::new(false);
            f.fail(fp);
            let before = snapshot(f._tmp.path());
            f.undo(explicit, true).unwrap();
            assert_eq!(
                before,
                snapshot(f._tmp.path()),
                "resume preview wrote at {fp:?}"
            );
            if matches!(
                fp,
                AfterWorktreeRemoveBeforePersist
                    | AfterWorktreeRemoveBeforeSlotRelease
                    | AfterFirstCopyDeletion
            ) {
                f.drift("c");
                assert!(f.undo(explicit, false).is_err());
                git(&f.root, &["update-ref", "refs/heads/c", &f.before]);
            }
            f.undo(explicit, false).unwrap();
            f.assert_done(false);
        }
    }
    for fp in [
        AfterMoveRefCas,
        BeforeFamilyPublish,
        BeforeJournalStamp,
        AfterJournalStampBeforeMarkerPersist,
        AfterMarkerPersistBeforeClear,
    ] {
        for explicit in [false, true] {
            let f = Fixture::new(true);
            f.fail(fp);
            let before = snapshot(f._tmp.path());
            f.undo(explicit, true).unwrap();
            assert_eq!(before, snapshot(f._tmp.path()));
            f.drift("c");
            assert!(
                f.undo(explicit, false).is_err(),
                "unchanged branch drift at {fp:?}"
            );
            git(&f.root, &["update-ref", "refs/heads/c", &f.before]);
            fs::write(f.wt.join("tracked"), "diverged index\n").unwrap();
            git(&f.wt, &["add", "tracked"]);
            let e = f.undo(explicit, false).unwrap_err();
            assert!(e.to_string().contains("diverged index"), "{e}");
            git(&f.wt, &["reset", "--hard", &f.before]);
            // Pending recovery must beat newer history and reject a different explicit ID.
            let other = JournalEntry::new(JournalVerb::Other("later".into()), true, "later");
            append_entry(&f.common, &other).unwrap();
            assert!(
                run_undo(
                    &f.root,
                    &WtEnv::empty(),
                    &UndoOptions {
                        op_id: Some(other.op_id.clone()),
                        ..Default::default()
                    }
                )
                .unwrap_err()
                .to_string()
                .contains("finish vwt undo")
            );
            f.undo(explicit, false).unwrap();
            f.assert_done(true);
            assert!(
                list_entries(&f.common)
                    .unwrap()
                    .iter()
                    .find(|e| e.op_id == other.op_id)
                    .unwrap()
                    .undone_at_ms
                    .is_none()
            );
        }
    }
}

#[test]
fn p5a2_copy_resume_refuses_replaced_worktree_and_unrelated_slot_owner() {
    let f = Fixture::new(false);
    f.fail(SubtreeUndoFailpoint::AfterWorktreeRemoveBeforePersist);
    fs::create_dir(&f.wt).unwrap();
    assert!(f.undo(false, false).is_err());
    fs::remove_dir(&f.wt).unwrap();
    let alloc = SlotAllocator::new(&f.common, "test", 100);
    alloc.release(&f.wt).unwrap();
    let other = f._tmp.path().join("other");
    fs::create_dir(&other).unwrap();
    assert_eq!(
        alloc
            .allocate(&other, "other", false, &[other.clone()])
            .unwrap()
            .slot,
        f.slot
    );
    assert!(
        f.undo(false, false)
            .unwrap_err()
            .to_string()
            .contains("unrelated path")
    );
    alloc.release(&other).unwrap();
    f.undo(false, false).unwrap();
    f.assert_done(false);
}

#[test]
fn p5a2_move_recovers_cas_before_checkout_sync_and_leases_relocated_checkout() {
    for completed in [false, true] {
        let mut f = Fixture::new(true);
        f.fail(SubtreeUndoFailpoint::AfterMoveRefCas);
        // Recreate the actual crash window after CAS but before read-tree.
        git(&f.wt, &["read-tree", "-m", "-u", &f.before, &f.after]);
        let mut m = read_pending_subtree_undo_readonly(&f.common)
            .unwrap()
            .unwrap();
        if !completed {
            m.completed_refs.remove("b");
            m.in_flight_ref = Some("b".into());
        }
        fs::write(
            f.common.join("vwt/journal/subtree-undo.json"),
            serde_json::to_vec(&m).unwrap(),
        )
        .unwrap();
        let relocated = f._tmp.path().join("relocated");
        git(
            &f.root,
            &[
                "worktree",
                "move",
                f.wt.to_str().unwrap(),
                relocated.to_str().unwrap(),
            ],
        );
        f.wt = relocated;
        let before = snapshot(f._tmp.path());
        f.undo(false, true).unwrap();
        assert_eq!(before, snapshot(f._tmp.path()));
        f.undo(false, false).unwrap();
        f.assert_done(true);
    }
}

#[test]
fn p5a2_journal_wire_roundtrip_and_gc_preserve_pending_subtree() {
    let f = Fixture::new(true);
    let e = list_entries(&f.common).unwrap().pop().unwrap();
    let raw = serde_json::to_string(&e).unwrap();
    assert!(raw.contains("subtree_move"));
    assert_eq!(serde_json::from_str::<JournalEntry>(&raw).unwrap(), e);
    assert_eq!(
        serde_json::to_string(&JournalVerb::SubtreeCopy).unwrap(),
        "\"subtree_copy\""
    );
    f.fail(SubtreeUndoFailpoint::BeforeJournalStamp);
    let repo = RepoContext::discover(&f.root).unwrap();
    let gc = gc_expired_history(&repo, 0, false).unwrap();
    assert_eq!(gc.expired_journal_entries, 0);
    f.undo(false, false).unwrap();
    f.assert_done(true);
}

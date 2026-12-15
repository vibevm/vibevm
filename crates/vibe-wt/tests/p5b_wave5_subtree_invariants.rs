specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
#[path = "p5b_wave5_subtree_matrix.rs"]
mod matrix;
use matrix::*;
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};
use vibe_wt::{RepoContext, family::*, lease::*, ops_subtree::*};

fn names(selection: &SubtreeSelection) -> BTreeSet<String> {
    selection.branches.iter().map(|b| b.name.clone()).collect()
}
fn strings(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|s| (*s).into()).collect()
}
fn selection_fixture() -> Fixture {
    let mut f = fixture("A-flat");
    for (old, new) in [("A", "feat/a"), ("B", "feat/b"), ("C", "feat/c")] {
        git(&f.main, &["branch", "-m", old, new]);
        let mut b = f.before.branches.remove(&local_branch_ref(old)).unwrap();
        b.name = new.into();
        b.full_ref = local_branch_ref(new);
        f.before.branches.insert(b.full_ref.clone(), b);
        for b in f.before.branches.values_mut() {
            if b.logical_parent == Some(local_branch_ref(old)) {
                b.logical_parent = Some(local_branch_ref(new));
            }
            if b.merge_target == Some(local_branch_ref(old)) {
                b.merge_target = Some(local_branch_ref(new));
            }
        }
        for p in f.before.places.values_mut() {
            if p.attachment.attached_branch() == Some(old) {
                p.attachment = PlaceAttachment::Attached { branch: new.into() };
                p.head_cursor.as_mut().unwrap().attached_branch = Some(new.into());
            }
        }
    }
    let tip = git(&f.b, &["rev-parse", "HEAD"]);
    let ext = f._tmp.path().join("wt_ext");
    git(
        &f.main,
        &[
            "worktree",
            "add",
            "-b",
            "feat/ext-dep",
            ext.to_str().unwrap(),
            &tip,
        ],
    );
    let mut p = f.before.places["wt3"].clone();
    p.id = "wt4".into();
    p.path = ext.to_string_lossy().into();
    p.label = "external".into();
    p.git_id = "worktrees/wt_ext".into();
    p.parent_place = Some("wt0".into());
    p.rainbow_slot = 4;
    p.attachment = PlaceAttachment::Attached {
        branch: "feat/ext-dep".into(),
    };
    p.head_cursor.as_mut().unwrap().attached_branch = Some("feat/ext-dep".into());
    f.before.places.insert(p.id.clone(), p);
    f.before.next_id = 5;
    let mut b = f.before.branches["refs/heads/feat/c"].clone();
    b.name = "feat/ext-dep".into();
    b.full_ref = local_branch_ref(&b.name);
    b.home = BranchHome::Active {
        place_id: "wt4".into(),
    };
    b.fork_frontier = vec![tip];
    f.before.branches.insert(b.full_ref.clone(), b.clone());
    git(&f.main, &["branch", "sibling", "main"]);
    b.name = "sibling".into();
    b.full_ref = local_branch_ref(&b.name);
    b.logical_parent = Some(local_branch_ref("main"));
    b.merge_target = b.logical_parent.clone();
    b.home = BranchHome::Deferred {
        place_id: "wt1".into(),
    };
    b.fork_frontier = vec![git(&f.main, &["rev-parse", "main"])];
    f.before.branches.insert(b.full_ref.clone(), b);
    save(&mut f);
    f
}
#[test]
fn p5b3_axis_by_place_vs_by_branch_multi_level_and_external_dependents() {
    let mut cells_verified = 0;
    for by in [SubtreeBy::Place, SubtreeBy::Branch] {
        for include in [false, true] {
            for copy in [false, true] {
                let f = selection_fixture();
                let repo = RepoContext::discover(&f.main).unwrap();
                let selector = if by == SubtreeBy::Place {
                    "wt1"
                } else {
                    "feat/a"
                };
                let s = resolve_subtree_selection(&repo, &f.before, selector, by, "main", include)
                    .unwrap();
                let expected = match (by, include) {
                    (SubtreeBy::Place, false) => {
                        strings(&["feat/a", "feat/b", "feat/c", "sibling"])
                    }
                    (SubtreeBy::Place, true) => {
                        strings(&["feat/a", "feat/b", "feat/c", "sibling", "feat/ext-dep"])
                    }
                    (SubtreeBy::Branch, _) => {
                        strings(&["feat/a", "feat/b", "feat/c", "feat/ext-dep"])
                    }
                };
                assert_eq!(names(&s), expected);
                let preview =
                    build_subtree_preview(&repo, &f.before, &s, "main", SubtreeStrategy::AsIs)
                        .unwrap();
                assert_eq!(
                    preview
                        .external_dependents
                        .iter()
                        .any(|b| b.name == "feat/ext-dep"),
                    by == SubtreeBy::Place && !include
                );
                assert_eq!(
                    s.places.iter().any(|p| p.place_id == "wt4"),
                    by == SubtreeBy::Branch || include
                );
                let before = baseline(&f);
                verify_wave5_seven_invariants(&f.main, &before);
                let mut after = before.clone();
                let (id, operated) = if copy {
                    let r = run_subtree_copy(
                        &f.main,
                        &env(&f),
                        &SubtreeCopyOptions {
                            selector: selector.into(),
                            to: "main".into(),
                            by,
                            include_dependents: include,
                            create_worktrees: true,
                            ..Default::default()
                        },
                    )
                    .unwrap();
                    add_copy_expectations(&f, &mut after, &r);
                    (
                        r.journal_op_id,
                        r.copied
                            .iter()
                            .map(|e| e.source_branch.clone())
                            .collect::<BTreeSet<_>>(),
                    )
                } else {
                    let r = run_subtree_move(
                        &f.main,
                        &env(&f),
                        &SubtreeMoveOptions {
                            selector: selector.into(),
                            to: "main".into(),
                            by,
                            include_dependents: include,
                            ..Default::default()
                        },
                    )
                    .unwrap();
                    (
                        r.journal_op_id,
                        r.moved_branches.iter().map(|e| e.branch.clone()).collect(),
                    )
                };
                assert_eq!(operated, expected);
                if by == SubtreeBy::Place && !include {
                    assert_eq!(
                        f.doc().branches["refs/heads/feat/ext-dep"],
                        f.before.branches["refs/heads/feat/ext-dep"]
                    );
                    assert_eq!(f.doc().places["wt4"], f.before.places["wt4"]);
                }
                if by == SubtreeBy::Branch {
                    assert_eq!(
                        f.doc().branches["refs/heads/sibling"],
                        f.before.branches["refs/heads/sibling"]
                    );
                }
                verify_wave5_seven_invariants(&f.main, &after);
                undo(&f, &id).unwrap();
                verify_wave5_seven_invariants(&f.main, &before);
                cells_verified += 1;
            }
        }
    }
    assert!(cells_verified > 0);
    assert_eq!(cells_verified, 8);
}
fn replace<T>(v: &mut [(PathBuf, T)], p: &Path, value: T) {
    v.iter_mut().find(|x| x.0 == p).unwrap().1 = value;
}
#[cfg(unix)]
fn ignored_links(f: &Fixture, suffix: &str) {
    fs::write(
        f.common.join("info/exclude"),
        format!(".env.local\nassets/\nparent-assets{suffix}\n"),
    )
    .unwrap();
    fs::create_dir(f.a.join("assets")).unwrap();
    fs::write(f.a.join("assets/payload"), b"owned asset\0\n").unwrap();
    fs::write(f.b.join(".env.local"), b"PRIVATE=exact\n").unwrap();
    std::os::unix::fs::symlink(f.a.join("assets"), f.b.join("parent-assets")).unwrap();
}
fn materialized(mut t: WorktreeTreeOracle) -> WorktreeTreeOracle {
    t.entries
        .insert("parent-assets".into(), WorktreeEntryKind::Directory);
    t.entries.insert(
        "parent-assets/payload".into(),
        WorktreeEntryKind::RegularFile {
            executable: false,
            bytes: b"owned asset\0\n".to_vec(),
        },
    );
    t
}
fn add_ignored(f: &Fixture, o: &mut Wave5InvariantOracle) {
    o.expected_ignored.extend([
        (f.b.join(".env.local"), b"PRIVATE=exact\n".to_vec()),
        (f.a.join("assets/payload"), b"owned asset\0\n".to_vec()),
    ]);
}
#[test]
#[cfg(unix)]
fn p5b3_axis_dirty_tracked_staged_untracked_ignored_and_dir_symlink() {
    let f = fixture("A-flat");
    let clean_index = index(&f.b);
    let clean_tree = tree(&f.b);
    let h = bytes(&f.b, &["show", "HEAD:value"]);
    fs::write(f.b.join("value"), b"S staged\n").unwrap();
    git(&f.b, &["add", "value"]);
    fs::write(f.b.join("value"), b"W working\n").unwrap();
    fs::write(f.b.join("notes"), b"untracked\0\n").unwrap();
    ignored_links(&f, "/");
    assert_ne!(h, b"S staged\n");
    assert_ne!(h, b"W working\n");
    assert_ne!(b"S staged\n".as_slice(), b"W working\n".as_slice());
    assert_eq!(bytes(&f.b, &["show", ":value"]), b"S staged\n");
    let mut before = baseline(&f);
    add_ignored(&f, &mut before);
    verify_wave5_seven_invariants(&f.main, &before);
    let mut opts = f.copy();
    opts.with_uncommitted = true;
    let r = run_subtree_copy(&f.main, &env(&f), &opts).unwrap();
    let mut after = before.clone();
    add_copy_expectations(&f, &mut after, &r);
    let copied = r
        .copied
        .iter()
        .find(|e| e.source_branch == "B")
        .unwrap()
        .worktree_path
        .as_ref()
        .unwrap();
    replace(&mut after.expected_indexes, copied, clean_index.clone());
    replace(
        &mut after.expected_status,
        copied,
        b" M value\0?? notes\0".to_vec(),
    );
    let mut copied_tree = materialized(
        before
            .expected_trees
            .iter()
            .find(|x| x.0 == f.b)
            .unwrap()
            .1
            .clone(),
    );
    copied_tree.entries.remove(".env.local");
    replace(&mut after.expected_trees, copied, copied_tree);
    assert!(
        !fs::symlink_metadata(copied.join("parent-assets"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
    verify_wave5_seven_invariants(&f.main, &after);
    assert!(undo(&f, &r.journal_op_id).is_err());
    verify_wave5_seven_invariants(&f.main, &after);
    // Reset only disposable copies. Ignored content independently blocks undo.
    for e in &r.copied {
        let p = e.worktree_path.as_ref().unwrap();
        git(p, &["reset", "--hard"]);
        git(p, &["clean", "-fd"]);
    }
    assert!(undo(&f, &r.journal_op_id).is_err());
    for e in &r.copied {
        let p = e.worktree_path.as_ref().unwrap();
        git(p, &["clean", "-fdx"]);
    }
    replace(&mut after.expected_trees, copied, clean_tree);
    replace(&mut after.expected_status, copied, vec![]);
    verify_wave5_seven_invariants(&f.main, &after);
    undo(&f, &r.journal_op_id).unwrap();
    verify_wave5_seven_invariants(&f.main, &before);

    let f = fixture("A-flat");
    ignored_links(&f, "");
    let mut before = baseline(&f);
    add_ignored(&f, &mut before);
    verify_wave5_seven_invariants(&f.main, &before);
    let repo = RepoContext::discover(&f.main).unwrap();
    let selected =
        resolve_subtree_selection(&repo, &f.before, "B", SubtreeBy::Branch, "main", false).unwrap();
    let plan = plan_accumulate_rewrite(&repo, &selected, "main", false).unwrap();
    let mut after = before.clone();
    after.accumulate = true;
    after.rewritten_tips = plan.rewritten_tips;
    verify_wave5_seven_invariants(&f.main, &after);
    let mut opts = f.mov();
    opts.strategy = SubtreeStrategy::Accumulate;
    let r = run_subtree_move(&f.main, &env(&f), &opts).unwrap();
    let changed = materialized(
        before
            .expected_trees
            .iter()
            .find(|x| x.0 == f.b)
            .unwrap()
            .1
            .clone(),
    );
    replace(&mut after.expected_trees, &f.b, changed);
    assert!(status(&f.b).is_empty());
    assert!(
        !fs::symlink_metadata(f.b.join("parent-assets"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
    verify_wave5_seven_invariants(&f.main, &after);
    undo(&f, &r.journal_op_id).unwrap();
    verify_wave5_seven_invariants(&f.main, &after);
    for b in f.before.branches.values() {
        assert_eq!(
            git(&f.main, &["rev-parse", &b.full_ref]),
            *b.last_tip.as_ref().unwrap()
        );
    }
    assert_eq!(
        f.doc().branches["refs/heads/B"].logical_parent,
        f.before.branches["refs/heads/B"].logical_parent
    );
}
fn refusal_snapshot(f: &Fixture) -> WorktreeTreeOracle {
    // Includes common-dir metadata, refs, journal, indexes, lock files and checkouts.
    tree(f._tmp.path())
}
#[test]
fn p5b3_axis_lease_refusal_and_only_root_as_is_vs_accumulate() {
    let f = fixture("A-flat");
    let lease = acquire_agent_lease(&f.common, &f.c, Some("C"), "matrix-owner").unwrap();
    let before = baseline(&f);
    let child = before.expected_leases.iter().find(|x| x.0 == f.c).unwrap();
    assert!(child.1.locked);
    let owner = child.1.owner.as_ref().unwrap();
    assert_eq!(owner.agent, "matrix-owner");
    assert!(owner.owner_proof_sha256.is_some());
    assert!(
        before
            .expected_leases
            .iter()
            .filter(|x| x.0 != f.c)
            .all(|x| !x.1.locked && x.1.owner.is_none())
    );
    verify_wave5_seven_invariants(&f.main, &before);
    for dry_run in [true, false] {
        let mut opts = f.mov();
        opts.dry_run = dry_run;
        let snapshot = refusal_snapshot(&f);
        let error = run_subtree_move(&f.main, &env(&f), &opts).unwrap_err();
        assert!(
            matches!(error, vibe_wt::WtError::WorktreeLeased { .. }),
            "{error}"
        );
        assert_eq!(refusal_snapshot(&f), snapshot);
        // SlotAllocator::list is deliberately outside the zero-mutation window.
        verify_wave5_seven_invariants(&f.main, &before);
    }
    lease.release();
    let mut released = before.clone();
    replace(
        &mut released.expected_leases,
        &f.c,
        LeaseState {
            locked: false,
            owner: None,
        },
    );
    verify_wave5_seven_invariants(&f.main, &released);
    let mut opts = f.mov();
    opts.descendants_together = false;
    let r = run_subtree_move(&f.main, &env(&f), &opts).unwrap();
    assert_eq!(r.moved_branches.len(), 1);
    assert_eq!(r.moved_branches[0].branch, "B");
    assert_eq!(
        f.doc().branches["refs/heads/C"],
        f.before.branches["refs/heads/C"]
    );
    assert_eq!(f.doc().places["wt3"], f.before.places["wt3"]);
    verify_wave5_seven_invariants(&f.main, &released);
    undo(&f, &r.journal_op_id).unwrap();
    verify_wave5_seven_invariants(&f.main, &released);
    opts.strategy = SubtreeStrategy::Accumulate;
    for dry_run in [true, false] {
        opts.dry_run = dry_run;
        let snapshot = refusal_snapshot(&f);
        let error = run_subtree_move(&f.main, &env(&f), &opts).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("accumulate requires descendants together")
        );
        assert_eq!(refusal_snapshot(&f), snapshot);
        verify_wave5_seven_invariants(&f.main, &released);
    }
}

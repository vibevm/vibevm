#[path = "p1b_branch_commands_and_undo.rs"]
mod shared;
use shared::support::*;
use std::{fs, path::Path};

fn rename_marker(r: &RepoContext, old: &str, new: &str) -> PendingBranchOpMarker {
    let d = doc(r);
    let key = local_branch_ref(old);
    let before = d.branches[&key].clone();
    let prior = d
        .branches
        .values()
        .filter(|b| {
            b.logical_parent.as_deref() == Some(&key) || b.merge_target.as_deref() == Some(&key)
        })
        .map(|b| BranchEdgeSnapshot {
            child_full_ref: b.full_ref.clone(),
            logical_parent: b.logical_parent.clone(),
            merge_target: b.merge_target.clone(),
        })
        .collect();
    let id = next_op_id();
    PendingBranchOpMarker {
        idempotency_key: format!("branch:{id}"),
        op_id: id,
        action: PendingBranchOpAction::Rename {
            old_name: old.into(),
            new_name: new.into(),
            tip_oid: before.last_tip.clone().unwrap(),
            before_record: before,
            prior_child_edges: prior,
            attached_place_id: None,
            checked_out_path: None,
        },
    }
}
fn obstruct(path: &Path) {
    if path.is_file() {
        fs::remove_file(path).unwrap();
    }
    fs::create_dir(path).unwrap();
}

#[test]
fn all_branch_intents_resume_across_family_and_journal_publication_failures() {
    for site in ["family.lock", "ops-journal.jsonl"] {
        for verb in ["create", "rename", "delete", "set-target", "adopt"] {
            let (_t, p, env, r) = fixture();
            for name in ["a", "b"] {
                run_branch_create(&p, &env, name, None, None, false).unwrap();
            }
            let before = doc(&r).branches["refs/heads/a"].clone();
            let oid = before.last_tip.clone().unwrap();
            let action = match verb {
                "create" => PendingBranchOpAction::Create {
                    name: "created".into(),
                    base_oid: oid.clone(),
                    logical_parent: Some("refs/heads/main".into()),
                    merge_target: Some("refs/heads/main".into()),
                },
                "rename" => rename_marker(&r, "a", "renamed").action,
                "delete" => PendingBranchOpAction::Delete {
                    name: "a".into(),
                    tip_oid: oid.clone(),
                    backup_ref: backup_refs::create_unified_backup_ref_at_common(
                        &r.git_common_dir,
                        "a",
                        &oid,
                    )
                    .unwrap(),
                    force_delete: true,
                    before_record: Some(before.clone()),
                    prior_child_edges: vec![],
                    preserved_shelf_id: None,
                },
                "set-target" => PendingBranchOpAction::SetTarget {
                    branch_key: "refs/heads/a".into(),
                    target_key: "refs/heads/b".into(),
                    also_parent: false,
                    before_record: before.clone(),
                },
                _ => PendingBranchOpAction::Adopt {
                    branch_key: "refs/heads/a".into(),
                    parent_key: "refs/heads/b".into(),
                    also_target: false,
                    new_frontier: Some((vec![oid.clone()], ForkConfidence::Inferred)),
                    before_record: before.clone(),
                },
            };
            let id = next_op_id();
            let m = PendingBranchOpMarker {
                op_id: id.clone(),
                idempotency_key: format!("branch:{id}"),
                action,
            };
            write_pending_branch_op(&r.git_common_dir, &m).unwrap();
            match verb {
                "create" => {
                    git(&p, &["branch", "created"]);
                }
                "rename" => {
                    git(&p, &["branch", "-m", "a", "renamed"]);
                }
                "delete" => {
                    git(&p, &["branch", "-D", "a"]);
                }
                _ => (),
            }
            let run = || match verb {
                "create" => run_branch_create(&p, &env, "created", None, None, false),
                "rename" => run_branch_rename(&p, &env, "a", "renamed", false),
                "delete" => run_branch_delete(&p, &env, "a", true, false),
                "set-target" => run_branch_set_target(&p, &env, "a", "b", false, false),
                _ => run_branch_adopt(&p, &env, "a", "b", false, true, false),
            };
            let block = r.git_common_dir.join("vwt").join(site);
            let saved = fs::read(&block).unwrap();
            obstruct(&block);
            assert!(run().is_err(), "{verb} {site}");
            assert_eq!(
                read_pending_branch_op_readonly(&r.git_common_dir)
                    .unwrap()
                    .unwrap(),
                m
            );
            fs::remove_dir(&block).unwrap();
            fs::write(&block, saved).unwrap();
            let report = run().unwrap();
            assert_eq!(report.undo_id, Some(id.clone()));
            undo(&p, &env, Some(id), false);
            check(&r);
            let after = doc(&r).branches["refs/heads/a"].clone();
            assert_eq!(after.logical_parent, before.logical_parent);
            assert_eq!(after.merge_target, before.merge_target);
        }
    }
}
#[test]
fn p1b_forward_branch_mutations_recover_across_ref_family_and_journal_failures_fence_cross_family_ops_and_protect_pending_gc()
 {
    let (_t, p, env, r) = fixture();
    run_branch_create(&p, &env, "a", None, None, false).unwrap();
    run_branch_create(&p, &env, "child", Some("a"), None, false).unwrap();
    let m = rename_marker(&r, "a", "new");
    write_pending_branch_op(&r.git_common_dir, &m).unwrap();
    git(&p, &["branch", "-m", "a", "new"]);
    let lock = r.git_common_dir.join("vwt/family.lock");
    obstruct(&lock);
    assert!(run_branch_rename(&p, &env, "a", "new", false).is_err());
    let before = snapshot(&p);
    for dry in [true, false] {
        let err = if dry {
            preview_switch_in_place(&p, &env, &opts("main", false)).unwrap_err()
        } else {
            run_switch_in_place(&p, &env, &opts("main", false)).unwrap_err()
        };
        assert!(matches!(err, WtError::SafetyGate { gate, .. } if gate == "pending-branch-op"));
        assert_eq!(snapshot(&p), before);
    }
    assert!(
        run_undo(&p, &env, &Default::default())
            .unwrap_err()
            .to_string()
            .contains(&m.recovery_command())
    );
    fs::remove_dir(&lock).unwrap();
    // Persist an intermediate observation that discovered new and repaired old edges.
    reconcile(&FamilyStore::new(&r.git_common_dir)).unwrap();
    let repaired = run_branch_rename(&p, &env, "a", "new", false).unwrap();
    assert_eq!(repaired.undo_id.as_deref(), Some(m.op_id.as_str()));
    assert_eq!(
        doc(&r).branches["refs/heads/child"]
            .logical_parent
            .as_deref(),
        Some("refs/heads/new")
    );
    assert!(
        read_pending_branch_op_readonly(&r.git_common_dir)
            .unwrap()
            .is_none()
    );
    undo(&p, &env, repaired.undo_id, false);
    check(&r);
    let b = doc(&r).branches["refs/heads/a"].clone();
    let backup = backup_refs::create_unified_backup_ref_at_common(
        &r.git_common_dir,
        "a",
        b.last_tip.as_ref().unwrap(),
    )
    .unwrap();
    let id = next_op_id();
    let m = PendingBranchOpMarker {
        op_id: id.clone(),
        idempotency_key: format!("branch:{id}"),
        action: PendingBranchOpAction::Delete {
            name: "a".into(),
            tip_oid: b.last_tip.clone().unwrap(),
            backup_ref: backup.clone(),
            force_delete: true,
            before_record: Some(b),
            prior_child_edges: vec![],
            preserved_shelf_id: None,
        },
    };
    write_pending_branch_op(&r.git_common_dir, &m).unwrap();
    git(&p, &["branch", "-D", "a"]);
    gc_expired_history(&r, 0, false).unwrap();
    git(&p, &["rev-parse", &backup]);
    run_branch_delete(&p, &env, "a", true, false).unwrap();
    undo(&p, &env, Some(id), false);
    check(&r);
    // An append failure retains a metadata intent and replays its frozen before state.
    let before = doc(&r).branches["refs/heads/a"].clone();
    let id = next_op_id();
    let m = PendingBranchOpMarker {
        op_id: id,
        idempotency_key: next_op_id(),
        action: PendingBranchOpAction::SetTarget {
            branch_key: "refs/heads/a".into(),
            target_key: "refs/heads/child".into(),
            also_parent: false,
            before_record: before,
        },
    };
    write_pending_branch_op(&r.git_common_dir, &m).unwrap();
    let journal = r.git_common_dir.join("vwt/ops-journal.jsonl");
    let saved = fs::read(&journal).unwrap();
    obstruct(&journal);
    assert!(run_branch_set_target(&p, &env, "a", "child", false, false).is_err());
    assert!(
        read_pending_branch_op_readonly(&r.git_common_dir)
            .unwrap()
            .is_some()
    );
    fs::remove_dir(&journal).unwrap();
    fs::write(&journal, saved).unwrap();
    let report = run_branch_set_target(&p, &env, "a", "child", false, false).unwrap();
    undo(&p, &env, report.undo_id, false);
    check(&r);
}

#[test]
fn p1b_branch_rename_undo_resumes_pre_family_and_post_family_stamp_failures_preserves_independent_single_edge_edits_migrates_new_children_and_refuses_renamed_edge_drift()
 {
    for state in [1, 2, 3] {
        let (_t, p, env, r) = fixture();
        for b in ["old", "other", "other_parent", "base"] {
            run_branch_create(&p, &env, b, Some("main"), None, false).unwrap();
        }
        run_branch_create(&p, &env, "c1", Some("old"), Some("main"), false).unwrap();
        run_branch_create(&p, &env, "c2", Some("base"), Some("old"), false).unwrap();
        let renamed = run_branch_rename(&p, &env, "old", "new", false).unwrap();
        run_branch_set_target(&p, &env, "c1", "other", false, false).unwrap();
        run_branch_adopt(&p, &env, "c2", "other_parent", false, false, false).unwrap();
        run_branch_create(&p, &env, "grandchild", Some("new"), None, false).unwrap();
        if state >= 2 {
            git(&p, &["branch", "-m", "new", "old"]);
        }
        if state == 3 {
            let mut b = doc(&r).branches["refs/heads/new"].clone();
            b.name = "old".into();
            b.full_ref = "refs/heads/old".into();
            restore_branch_undo_state(
                &FamilyStore::new(&r.git_common_dir),
                &[b],
                &["refs/heads/new".into()],
                &[],
                Some(("refs/heads/new", "refs/heads/old")),
                None,
            )
            .unwrap();
        }
        let before = snapshot(&p);
        undo(&p, &env, renamed.undo_id.clone(), true);
        assert_eq!(snapshot(&p), before);
        undo(&p, &env, renamed.undo_id, false);
        let d = doc(&r);
        assert_eq!(
            d.branches["refs/heads/c1"].logical_parent.as_deref(),
            Some("refs/heads/old")
        );
        assert_eq!(
            d.branches["refs/heads/c1"].merge_target.as_deref(),
            Some("refs/heads/other")
        );
        assert_eq!(
            d.branches["refs/heads/c2"].merge_target.as_deref(),
            Some("refs/heads/old")
        );
        assert_eq!(
            d.branches["refs/heads/c2"].logical_parent.as_deref(),
            Some("refs/heads/other_parent")
        );
        assert_eq!(
            d.branches["refs/heads/grandchild"]
                .logical_parent
                .as_deref(),
            Some("refs/heads/old")
        );
        check(&r);
        let rename = run_branch_rename(&p, &env, "old", "new", false).unwrap();
        run_branch_adopt(&p, &env, "c1", "main", false, false, false).unwrap();
        assert!(
            run_undo(
                &p,
                &env,
                &UndoOptions {
                    op_id: rename.undo_id,
                    ..Default::default()
                }
            )
            .is_err()
        );
        git(&p, &["rev-parse", "new"]);
    }
}

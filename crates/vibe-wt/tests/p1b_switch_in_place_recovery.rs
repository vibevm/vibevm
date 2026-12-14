#[path = "p1b_branch_commands_and_undo.rs"]
mod shared;
use shared::support::*;
use std::{fs, path::Path};
#[cfg(unix)]
fn hook(r: &RepoContext, body: &str) {
    use std::os::unix::fs::PermissionsExt;
    let path = r.git_common_dir.join("hooks/post-checkout");
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}
fn target_shelf(p: &Path, r: &RepoContext) -> String {
    put(p, "payload.txt", "target payload");
    let shelf = ShelfStore::new(&r.git_common_dir)
        .shelve_worktree(r, p, "a", Some("wt0"), true)
        .unwrap()
        .unwrap();
    set_branch_shelf_id(
        &FamilyStore::new(&r.git_common_dir),
        "a",
        Some(shelf.shelf_id.clone()),
    )
    .unwrap();
    fs::write(r.git_common_dir.join("info/exclude"), "payload.txt\n").unwrap();
    put(p, "payload.txt", "place-owned ignored collision");
    shelf.shelf_id
}
#[test]
fn p1b_switch_in_place_clean_and_dirty_conflict_rollbacks_created_branch_undo_conflict_and_rollback_obstructions()
 {
    for dirty in [false, true] {
        let (_t, p, env, r) = fixture();
        run_branch_create(&p, &env, "a", None, None, false).unwrap();
        let sid = target_shelf(&p, &r);
        if dirty {
            put(&p, "b.txt", "source payload");
        }
        #[cfg(unix)]
        if dirty {
            hook(
                &r,
                "if [ \"$(git branch --show-current)\" = main ]; then echo foreign > b.txt; fi",
            );
        }
        let err = run_switch_in_place(&p, &env, &opts("a", false)).unwrap_err();
        assert_eq!(git(&p, &["branch", "--show-current"]), "main");
        assert!(
            ShelfStore::new(&r.git_common_dir)
                .read_manifest(&sid)
                .is_ok()
        );
        #[cfg(unix)]
        if dirty {
            assert!(err.to_string().contains("rollback-shelf-restore-blocked"));
            let m = read_pending_in_place_readonly(&r.git_common_dir)
                .unwrap()
                .unwrap();
            assert_eq!(m.phase, PendingInPlacePhase::CompensatingRestoreSource);
            fs::remove_file(p.join("b.txt")).unwrap();
            fs::remove_file(r.git_common_dir.join("hooks/post-checkout")).unwrap();
            // Metadata obstruction after successful source restoration must retain the final phase.
            let lock = r.git_common_dir.join("vwt/family.lock");
            fs::remove_file(&lock).unwrap();
            fs::create_dir(&lock).unwrap();
            assert!(run_switch_in_place(&p, &env, &opts("a", false)).is_err());
            assert_eq!(
                read_pending_in_place_readonly(&r.git_common_dir)
                    .unwrap()
                    .unwrap()
                    .phase,
                PendingInPlacePhase::CompensatingPublishRollback
            );
            assert_eq!(fs::read(p.join("b.txt")).unwrap(), b"source payload");
            fs::remove_dir(lock).unwrap();
            assert!(
                run_switch_in_place(&p, &env, &opts("a", false))
                    .unwrap_err()
                    .to_string()
                    .contains("in-place-shelf-conflict")
            );
        }
        if !dirty {
            assert!(err.to_string().contains("in-place-shelf-conflict"));
        }
        assert!(
            read_pending_in_place_readonly(&r.git_common_dir)
                .unwrap()
                .is_none()
        );
        check(&r);
    }
    let (_t, p, env, r) = fixture();
    put(&p, "payload.txt", "old untracked");
    let created = run_switch_in_place(&p, &env, &opts("new", true)).unwrap();
    fs::write(r.git_common_dir.join("info/exclude"), "payload.txt\n").unwrap();
    put(&p, "payload.txt", "ignored collision");
    let err = run_undo(
        &p,
        &env,
        &UndoOptions {
            op_id: created.undo_id.clone(),
            ..Default::default()
        },
    )
    .unwrap_err();
    assert!(err.to_string().contains("undo-shelf-conflict"));
    assert_eq!(git(&p, &["branch", "--show-current"]), "new");
    let d = doc(&r);
    assert!(matches!(
        d.branches["refs/heads/new"].home,
        BranchHome::Active { .. }
    ));
    assert!(matches!(
        d.branches["refs/heads/main"].home,
        BranchHome::Deferred { .. }
    ));
    assert!(d.branches["refs/heads/main"].shelf_id.is_some());
    check(&r);
    fs::remove_file(p.join("payload.txt")).unwrap();
    undo(&p, &env, created.undo_id, false);
    check(&r);
    #[cfg(unix)]
    {
        let (_t, p, env, r) = fixture();
        put(&p, "only_on_main.gen", "tracked source");
        git(&p, &["add", "-f", "only_on_main.gen"]);
        git(&p, &["commit", "-qm", "source"]);
        git(&p, &["switch", "-c", "a"]);
        git(&p, &["rm", "only_on_main.gen"]);
        git(&p, &["commit", "-qm", "target"]);
        git(&p, &["switch", "main"]);
        ensure_initialized(&r.git_common_dir).unwrap();
        let sid = target_shelf(&p, &r);
        hook(
            &r,
            "if [ \"$(git branch --show-current)\" = a ]; then echo foreign > only_on_main.gen; fi",
        );
        assert!(
            run_switch_in_place(&p, &env, &opts("a", false))
                .unwrap_err()
                .to_string()
                .contains("rollback-checkout-obstructed")
        );
        assert_eq!(
            read_pending_in_place_readonly(&r.git_common_dir)
                .unwrap()
                .unwrap()
                .phase,
            PendingInPlacePhase::CompensatingCheckout
        );
        assert_eq!(fs::read(p.join("only_on_main.gen")).unwrap(), b"foreign\n");
        assert!(
            ShelfStore::new(&r.git_common_dir)
                .read_manifest(&sid)
                .is_ok()
        );
        fs::remove_file(p.join("only_on_main.gen")).unwrap();
        fs::remove_file(r.git_common_dir.join("hooks/post-checkout")).unwrap();
        assert!(run_switch_in_place(&p, &env, &opts("a", false)).is_err());
        assert!(
            read_pending_in_place_readonly(&r.git_common_dir)
                .unwrap()
                .is_none()
        );
        check(&r);
    }
}

#[test]
fn detached_forward_compensation_and_historical_undo_keep_detached_attachment() {
    let (_t, p, env, r) = fixture();
    run_branch_create(&p, &env, "a", None, None, false).unwrap();
    let sid = target_shelf(&p, &r);
    git(&p, &["switch", "--detach"]);
    reconcile(&FamilyStore::new(&r.git_common_dir)).unwrap();
    let head = git(&p, &["rev-parse", "HEAD"]);
    assert!(
        run_switch_in_place(&p, &env, &opts("a", false))
            .unwrap_err()
            .to_string()
            .contains("in-place-shelf-conflict")
    );
    assert!(matches!(
        doc(&r).places["wt0"].attachment,
        PlaceAttachment::Detached { .. }
    ));
    assert!(
        ShelfStore::new(&r.git_common_dir)
            .read_manifest(&sid)
            .is_ok()
    );
    check(&r);
    let created = run_switch_in_place(&p, &env, &opts("rescue", true)).unwrap();
    undo(&p, &env, created.undo_id, false);
    assert!(matches!(
        doc(&r).places["wt0"].attachment,
        PlaceAttachment::Detached { .. }
    ));
    assert_eq!(git(&p, &["rev-parse", "HEAD"]), head);
    check(&r);
}

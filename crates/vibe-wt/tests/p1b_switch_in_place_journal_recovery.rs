#[path = "p1b_branch_commands_and_undo.rs"]
mod shared;
use shared::support::*;
use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};

#[test]
#[ignore = "child probe invoked via opts.execute"]
fn p1b_child_probe_asserts_place_and_journal_locks_released() {
    let cwd = std::env::current_dir().unwrap();
    let repo = RepoContext::discover(&cwd).unwrap();
    let root = repo.worktree_root.as_deref().expect("worktree_root");
    assert_eq!(
        canonicalize_with_parents(&cwd),
        canonicalize_with_parents(root)
    );
    let guard = lease::acquire_mutation_lease_guard(
        &repo.git_common_dir,
        root,
        "parent MUST drop place_lease before opts.execute",
    )
    .expect("place_lease still held during opts.execute");
    let path = repo.git_common_dir.join("vwt/ops-journal.lock");
    assert!(path.is_file());
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .expect("open ops-journal.lock");
    file.try_lock()
        .expect("jlock (ops-journal.lock) MUST be released before opts.execute");
    file.unlock().expect("unlock ops-journal.lock");
    drop(guard);
    fs::write(
        repo.git_common_dir.join("vwt/p1b-lock-probe.ok"),
        "BOTH_LOCKS_RELEASED\n",
    )
    .unwrap();
}
fn write_hook(r: &RepoContext, name: &str, body: &str) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let p = r.git_common_dir.join("hooks").join(name);
        fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(p, fs::Permissions::from_mode(0o755)).unwrap();
    }
}
#[test]
fn p1b_shelf_write_ahead_idempotent_capture_and_restore_across_pin_index_lock_and_marker_interruptions()
 {
    for different in [false, true] {
        let (_t, p, env, r) = fixture();
        run_branch_create(&p, &env, "a", None, None, false).unwrap();
        let mut m = marker(&r, &p, "a", PendingInPlacePhase::ShelvingSource);
        let oid = if different {
            commit(&p, "extra", "different")
        } else {
            git(&p, &["rev-parse", "HEAD"])
        };
        put(&p, "dirty", "capture");
        let pin = format!("refs/vwt/shelf/{}", m.planned_source_shelf_id);
        git(&p, &["update-ref", &pin, &oid]);
        if different {
            git(&p, &["reset", "--hard", m.from_dest.target_oid()]);
            put(&p, "dirty", "capture");
        }
        let shelves = ShelfStore::new(&r.git_common_dir);
        fs::create_dir_all(
            shelves
                .shelves_dir()
                .join(format!(".staging-{}", m.planned_source_shelf_id)),
        )
        .unwrap();
        write_pending_in_place(&r.git_common_dir, &m).unwrap();
        let result = run_switch_in_place(&p, &env, &opts("a", false));
        assert_eq!(result.is_err(), different, "{result:?}");
        assert_eq!(git(&p, &["rev-parse", &pin]), oid);
        if !different {
            check(&r);
        }
        m.source_shelf_outcome = SourceShelfOutcome::CleanNone;
    }
    for foreign in [false, true] {
        let (_t, p, env, r) = fixture();
        run_branch_create(&p, &env, "a", None, None, false).unwrap();
        let m = marker(&r, &p, "a", PendingInPlacePhase::ShelvingSource);
        write_pending_in_place(&r.git_common_dir, &m).unwrap();
        put(&p, "one", "one");
        put(&p, "two", "two");
        let shelves = ShelfStore::new(&r.git_common_dir);
        shelves
            .shelve_worktree_with_id(
                &r,
                &p,
                "main",
                Some("wt0"),
                false,
                &m.planned_source_shelf_id,
                ShelfCaptureHooks::default(),
            )
            .unwrap();
        fs::remove_file(p.join("one")).unwrap();
        let lock = r.git_common_dir.join("index.lock");
        fs::write(&lock, "stale").unwrap();
        assert!(
            run_switch_in_place(&p, &env, &opts("a", false))
                .unwrap_err()
                .to_string()
                .contains("git-index-locked")
        );
        assert_eq!(fs::read(&lock).unwrap(), b"stale");
        fs::remove_file(lock).unwrap();
        if foreign {
            put(&p, "two", "user edit");
        }
        let result = run_switch_in_place(&p, &env, &opts("a", false));
        if foreign {
            assert!(
                result
                    .unwrap_err()
                    .to_string()
                    .contains("interrupted-shelf-capture-modified")
            );
            assert_eq!(fs::read(p.join("two")).unwrap(), b"user edit");
        } else {
            result.unwrap();
            assert!(!p.join("one").exists() && !p.join("two").exists());
            check(&r);
        }
    }
    let (_t, p, env, r) = fixture();
    run_branch_create(&p, &env, "a", None, None, false).unwrap();
    put(&p, "target", "restored");
    let shelves = ShelfStore::new(&r.git_common_dir);
    let sid = shelves
        .shelve_worktree(&r, &p, "a", Some("wt0"), true)
        .unwrap()
        .unwrap()
        .shelf_id;
    set_branch_shelf_id(&FamilyStore::new(&r.git_common_dir), "a", Some(sid.clone())).unwrap();
    let mut m = marker(&r, &p, "a", PendingInPlacePhase::UnshelvingTarget);
    m.source_shelf_outcome = SourceShelfOutcome::CleanNone;
    git(&p, &["switch", "a"]);
    shelves.unshelve_to_worktree(&r, &p, &sid, false).unwrap();
    write_pending_in_place(&r.git_common_dir, &m).unwrap();
    run_switch_in_place(&p, &env, &opts("a", false)).unwrap();
    assert_eq!(fs::read(p.join("target")).unwrap(), b"restored");
    assert!(!shelves.shelves_dir().join(sid).exists());
    check(&r);
}

fn wait_for(mut condition: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while !condition() {
        assert!(Instant::now() < end, "bounded handshake timed out");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn post_interruption_target_edit_is_not_overwritten() {
    let (_t, p, env, r) = fixture();
    run_branch_create(&p, &env, "a", None, None, false).unwrap();
    put(&p, "target", "saved");
    let shelves = ShelfStore::new(&r.git_common_dir);
    let sid = shelves
        .shelve_worktree(&r, &p, "a", Some("wt0"), true)
        .unwrap()
        .unwrap()
        .shelf_id;
    set_branch_shelf_id(&FamilyStore::new(&r.git_common_dir), "a", Some(sid.clone())).unwrap();
    let mut m = marker(&r, &p, "a", PendingInPlacePhase::UnshelvingTarget);
    m.source_shelf_outcome = SourceShelfOutcome::CleanNone;
    git(&p, &["switch", "a"]);
    shelves.unshelve_to_worktree(&r, &p, &sid, false).unwrap();
    write_pending_in_place(&r.git_common_dir, &m).unwrap();
    put(&p, "target", "third party edit");
    assert!(run_switch_in_place(&p, &env, &opts("a", false)).is_err());
    assert_eq!(fs::read(p.join("target")).unwrap(), b"third party edit");
    assert!(shelves.read_manifest(&sid).is_ok());
}
#[test]
fn p1b_forward_and_undo_publication_failures_two_place_jlock_admission_barrier_same_branch_lease_and_lock_release_cross_marker_fencing_zero_retention_gc_and_recovery_dry_run()
 {
    let (t, p, env, r) = fixture();
    run_branch_create(&p, &env, "a", None, None, false).unwrap();
    run_branch_create(&p, &env, "b", None, None, false).unwrap();
    let q = t.path().join("wt2");
    git(&p, &["worktree", "add", q.to_str().unwrap(), "b"]);
    reconcile(&FamilyStore::new(&r.git_common_dir)).unwrap();
    let probe = r.git_common_dir.join("vwt/p1b-lock-probe.ok");
    let cd = t.path().join("cd");
    let argv = vec![
        std::env::current_exe()
            .unwrap()
            .to_string_lossy()
            .into_owned(),
        "--exact".into(),
        "p1b_child_probe_asserts_place_and_journal_locks_released".into(),
        "--ignored".into(),
        "--nocapture".into(),
    ];
    let mut o = opts("b", false);
    o.execute = argv.clone();
    o.no_cd = false;
    let mut env2 = env.clone();
    env2.directive_cd_file = Some(cd.clone());
    let lease = lease::acquire_agent_lease(&r.git_common_dir, &q, Some("b"), "foreign").unwrap();
    assert!(matches!(
        run_switch_in_place(&q, &env2, &o),
        Err(WtError::WorktreeLeased { .. })
    ));
    assert!(!cd.exists() && !probe.exists());
    drop(lease);
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(r.git_common_dir.join("vwt/ops-journal.lock"))
        .unwrap();
    file.lock().unwrap();
    std::thread::scope(|scope| {
        let worker = scope.spawn(|| run_switch_in_place(&q, &env2, &o));
        wait_for(|| {
            assert!(
                !worker.is_finished(),
                "same-branch worker did not hold place_lease while blocked on ops-journal.lock"
            );
            match lease::acquire_mutation_lease_guard(
                &r.git_common_dir,
                &q,
                "same-branch-handshake",
            ) {
                Ok(g) => {
                    drop(g);
                    false
                }
                Err(WtError::WorktreeLeased { .. }) => true,
                Err(e) => panic!("{e}"),
            }
        });
        let mut m = marker(&r, &p, "a", PendingInPlacePhase::ShelvingSource);
        m.op_id = "op-wt1-same-branch-race".into();
        write_pending_in_place(&r.git_common_dir, &m).unwrap();
        file.unlock().unwrap();
        assert!(
            matches!(worker.join().unwrap(), Err(WtError::SafetyGate { gate, .. }) if gate == "pending-in-place-switch")
        );
        assert_eq!(
            read_pending_in_place_readonly(&r.git_common_dir)
                .unwrap()
                .unwrap()
                .op_id,
            "op-wt1-same-branch-race"
        );
        assert!(!cd.exists() && !probe.exists());
    });
    clear_pending_in_place(&r.git_common_dir).unwrap();
    let result = run_switch_in_place(&q, &env2, &o).unwrap();
    assert!(result.noop);
    assert_eq!(result.executed_exit_code, Some(0));
    assert_eq!(fs::read_to_string(&probe).unwrap(), "BOTH_LOCKS_RELEASED\n");
    fs::remove_file(&probe).unwrap();
    let mut create = opts("exec-probe", true);
    create.execute = argv;
    let result = run_switch_in_place(&q, &env, &create).unwrap();
    assert!(!result.noop && result.branch_created);
    assert_eq!(result.executed_exit_code, Some(0));
    assert_eq!(fs::read_to_string(&probe).unwrap(), "BOTH_LOCKS_RELEASED\n");
    fs::remove_file(&probe).unwrap();
    run_switch_in_place(&q, &env, &opts("-", false)).unwrap();
    #[cfg(unix)]
    {
        let hit = t.path().join("pre-admission");
        fs::write(
            q.join(".vwt.local.toml"),
            format!("[hooks]\npre_switch=['touch {}']\n", hit.display()),
        )
        .unwrap();
        file.lock().unwrap();
        std::thread::scope(|scope| {
            let worker = scope.spawn(|| run_switch_in_place(&q, &env, &opts("a", false)));
            wait_for(|| hit.exists());
            let mut m = marker(&r, &p, "a", PendingInPlacePhase::ShelvingSource);
            m.op_id = "op-wt1-first".into();
            write_pending_in_place(&r.git_common_dir, &m).unwrap();
            file.unlock().unwrap();
            assert!(
                matches!(worker.join().unwrap(), Err(WtError::SafetyGate { gate, .. }) if gate == "pending-in-place-switch")
            );
        });
        for dry in [true, false] {
            for result in [
                run_branch_create(&p, &env, "blocked", None, None, dry),
                run_branch_rename(&p, &env, "a", "blocked", dry),
                run_branch_delete(&p, &env, "a", true, dry),
                run_branch_set_target(&p, &env, "a", "main", false, dry),
                run_branch_adopt(&p, &env, "a", "main", false, false, dry),
            ] {
                assert!(
                    matches!(result, Err(WtError::SafetyGate { gate, .. }) if gate == "pending-in-place-switch")
                );
            }
        }
        clear_pending_in_place(&r.git_common_dir).unwrap();
        let lock = r.git_common_dir.join("vwt/family.lock");
        write_hook(
            &r,
            "post-checkout",
            &format!("rm -f '{}'\nmkdir '{}'", lock.display(), lock.display()),
        );
        assert!(run_switch_in_place(&p, &env, &opts("a", false)).is_err());
        assert_eq!(
            read_pending_in_place_readonly(&r.git_common_dir)
                .unwrap()
                .unwrap()
                .phase,
            PendingInPlacePhase::PublishingMetadata
        );
        let before = snapshot(&p);
        preview_switch_in_place(&p, &env, &opts("a", false)).unwrap();
        assert_eq!(snapshot(&p), before);
        fs::remove_dir(&lock).unwrap();
        fs::remove_file(r.git_common_dir.join("hooks/post-checkout")).unwrap();
        run_switch_in_place(&p, &env, &opts("a", false)).unwrap();
        check(&r);
        let created = run_switch_in_place(&p, &env, &opts("new", true)).unwrap();
        write_hook(
            &r,
            "reference-transaction",
            &format!(
                "if [ \"$1\" = committed ]; then while read old new ref; do if [ \"$ref\" = refs/heads/new ] && [ \"$new\" = {} ]; then rm -f '{}'; mkdir '{}'; fi; done; fi",
                "0".repeat(40),
                lock.display(),
                lock.display()
            ),
        );
        assert!(
            run_undo(
                &p,
                &env,
                &UndoOptions {
                    op_id: created.undo_id.clone(),
                    ..Default::default()
                }
            )
            .is_err()
        );
        let m = read_pending_in_place_readonly(&r.git_common_dir)
            .unwrap()
            .unwrap();
        assert_eq!(m.phase, PendingInPlacePhase::PublishingMetadata);
        gc_expired_history(&r, 0, false).unwrap();
        assert!(
            list_entries(&r.git_common_dir)
                .unwrap()
                .iter()
                .any(|e| Some(&e.op_id) == created.undo_id.as_ref())
        );
        git(&p, &["rev-parse", m.backup_ref.as_ref().unwrap()]);
        let before = snapshot(&p);
        undo(&p, &env, created.undo_id.clone(), true);
        assert_eq!(snapshot(&p), before);
        fs::remove_dir(lock).unwrap();
        fs::remove_file(r.git_common_dir.join("hooks/reference-transaction")).unwrap();
        undo(&p, &env, created.undo_id, false);
        check(&r);
    }
}

use vibe_wt::family::{SevenInvariantExpectations, verify_seven_invariants};

#[test]
fn p1c_step0_seven_invariant_validator_exists() {
    let _ = SevenInvariantExpectations::default();
    let _ = verify_seven_invariants;
}

#[path = "p1b_branch_commands_and_undo.rs"]
mod shared;
use shared::support::*;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use vibe_wt::family::*;
const SECRET: &[u8] = b"TOP_SECRET_ENV_LOCAL_TOKEN_9911";
fn green(r: &RepoContext, e: &WtEnv, x: &SevenInvariantExpectations) {
    verify_seven_invariants(r, e, x).unwrap();
}
fn cli(p: &Path, e: &WtEnv, args: &[&str]) -> String {
    let o = Command::new(env!("CARGO_BIN_EXE_vwt"))
        .current_dir(p)
        .args(args)
        .env("HOME", e.home.as_ref().unwrap())
        .env("XDG_CONFIG_HOME", e.xdg_config_home.as_ref().unwrap())
        .env_remove("ORCA_TERMINAL_HANDLE")
        .output()
        .unwrap();
    assert!(o.status.success(), "{args:?}: {o:?}");
    String::from_utf8(o.stdout).unwrap()
}
fn setup() -> (tempfile::TempDir, PathBuf, WtEnv, RepoContext) {
    let (t, p, mut e, r) = fixture();
    e.home = Some(t.path().join("home"));
    e.xdg_config_home = Some(t.path().join("home/xdg"));
    (t, p, e, r)
}
fn add(p: &Path, e: &WtEnv, name: &str) -> PathBuf {
    run_switch(
        p,
        e,
        &SwitchOptions {
            target: name.into(),
            create: true,
            no_cd: true,
            yes: true,
            ..Default::default()
        },
    )
    .unwrap()
    .target_path
}
fn expected(r: &RepoContext, id: &str) -> ExpectedPlaceState {
    let d = doc(r);
    let p = Path::new(&d.places[id].path);
    ExpectedPlaceState {
        place_id: id.into(),
        expected_index: Some(capture_index_oracle(r, p).unwrap()),
        expected_oracle: Some(capture_worktree_oracle(p).unwrap()),
        ..Default::default()
    }
}
fn shelf(r: &RepoContext, branch: &str) -> ExpectedShelfState {
    let id = doc(r).branches[&local_branch_ref(branch)]
        .shelf_id
        .clone()
        .unwrap();
    let file = |executable, bytes: &[u8]| ExpectedShelfEntry::RegularFile {
        executable,
        bytes: bytes.to_vec(),
    };
    ExpectedShelfState {
        branch_full_ref: local_branch_ref(branch),
        shelf_id: id,
        expected_staged: vec![("base".into(), file(false, b"staged-v2"))],
        expected_working: vec![
            ("base".into(), file(false, b"working-v3")),
            ("deleted".into(), ExpectedShelfEntry::Deleted),
            ("script".into(), file(true, b"echo changed")),
        ],
        expected_untracked: vec![
            (".env.local".into(), file(false, SECRET)),
            (
                "link".into(),
                ExpectedShelfEntry::Symlink {
                    target: "base".into(),
                },
            ),
        ],
    }
}
fn resources(p: &Path, e: &WtEnv, r: &RepoContext) {
    let up = "mkdir -p target; printf running:slot=$VWT_SLOT:branch=$VWT_BRANCH > target/db.state; echo up:slot=$VWT_SLOT:branch=$VWT_BRANCH >> target/db.events";
    let down =
        "rm -f target/db.state; echo down:slot=$VWT_SLOT:branch=$VWT_BRANCH >> target/db.events";
    let check = "test -f target/db.state";
    let mut cfg = config::WtConfigLayer::default();
    cfg.resources.push(config::ResourceSpec {
        name: "db".into(),
        up: up.into(),
        down: down.into(),
        check: Some(check.into()),
    });
    commit(p, ".vwt.toml", &toml::to_string(&cfg).unwrap());
    commit(p, "deleted", "delete me");
    commit(p, "script", "echo original");
    let mut a = config::ApprovalsStore::default();
    for c in [up, down, check] {
        a.approve(&r.git_common_dir.to_string_lossy(), c).unwrap();
    }
    a.save(&e.approvals_path().unwrap()).unwrap();
}
fn dirty(p: &Path) {
    put(p, "base", "staged-v2");
    git(p, &["add", "base"]);
    put(p, "base", "working-v3");
    put(p, "script", "echo changed");
    fs::remove_file(p.join("deleted")).unwrap();
    fs::write(p.join(".env.local"), SECRET).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(p.join("script"), fs::Permissions::from_mode(0o755)).unwrap();
        std::os::unix::fs::symlink("base", p.join("link")).unwrap();
    }
    fs::create_dir_all(p.join("target")).unwrap();
    put(p, "target/cache.bin", "cache");
}
fn resource(p: &Path) -> ExpectedResourceObservation {
    ExpectedResourceObservation {
        name: "db".into(),
        state_file: p.join("target/db.state"),
        expected_state_bytes: b"running:slot=1:branch=feat/billing".to_vec(),
        events_log_file: p.join("target/db.events"),
        expected_events_bytes: b"up:slot=1:branch=feat/billing\n".to_vec(),
    }
}
#[test]
fn p1c_scenario_a_migration_external_switch_detach_and_locked_offline_place_preserve_all_seven_invariants()
 {
    let (t, p, e, r) = setup();
    let s = FamilyStore::new(&r.git_common_dir);
    let a = t.path().join("alpha");
    let off = t.path().join("offline");
    git(
        &p,
        &["worktree", "add", "-qb", "feat/alpha", a.to_str().unwrap()],
    );
    git(
        &p,
        &[
            "worktree",
            "add",
            "-qb",
            "feat/offline",
            off.to_str().unwrap(),
        ],
    );
    git(&p, &["branch", "dormant"]);
    let mut d = overlay_live_inventory(&s).unwrap();
    d.schema = 1;
    d.revision = 1;
    d.prev_sha256 = None;
    let mut value = serde_json::to_value(&d).unwrap();
    value.as_object_mut().unwrap().remove("places");
    value.as_object_mut().unwrap().remove("branches");
    fs::create_dir_all(r.git_common_dir.join("vwt")).unwrap();
    fs::write(r.git_common_dir.join("vwt/family.json"), value.to_string()).unwrap();
    git(&p, &["worktree", "lock", off.to_str().unwrap()]);
    fs::remove_dir_all(&off).unwrap();
    reconcile(&s).unwrap();
    let x = SevenInvariantExpectations::default();
    green(&r, &e, &x);
    assert!(r.git_common_dir.join("vwt/family.v1.bak.json").exists());
    let before = doc(&r).branches["refs/heads/feat/alpha"].clone();
    assert_eq!(
        doc(&r).branches["refs/heads/dormant"].home,
        BranchHome::Shelved
    );
    assert!(
        doc(&r).branches["refs/heads/dormant"]
            .logical_parent
            .is_none()
    );
    git(&a, &["switch", "dormant"]);
    reconcile(&s).unwrap();
    green(&r, &e, &x);
    assert!(cli(&p, &e, &["family"]).contains("feat/alpha : dormant"));
    git(&a, &["switch", "--detach"]);
    reconcile(&s).unwrap();
    green(&r, &e, &x);
    assert!(cli(&p, &e, &["family"]).contains("feat/alpha : @"));
    let b = &doc(&r).branches["refs/heads/feat/alpha"];
    assert_eq!(
        b.home,
        BranchHome::Deferred {
            place_id: "wt1".into()
        }
    );
    assert_eq!(b.logical_parent, before.logical_parent);
    assert_eq!(b.fork_frontier, before.fork_frontier);
    for extra in [false, true] {
        let oid = git(
            &p,
            &[
                "commit-tree",
                "HEAD^{tree}",
                "-p",
                "feat/offline",
                "-m",
                "advance offline",
            ],
        );
        git(&p, &["update-ref", "refs/heads/feat/offline", &oid]);
        if extra {
            let q = t.path().join("extra");
            git(
                &p,
                &["worktree", "add", "-qb", "extra", q.to_str().unwrap()],
            );
            register_added_worktree(&s, &q).unwrap();
        } else {
            reconcile(&s).unwrap();
        }
        green(&r, &e, &x);
    }
}
#[test]
#[cfg(unix)]
fn p1c_scenario_b_dirty_shelf_index_modes_lease_lifetime_resources_collision_and_undo_preserve_all_seven_invariants()
 {
    let (_t, p, mut e, r) = setup();
    resources(&p, &e, &r);
    let wt = add(&p, &e, "feat/billing");
    let sibling = add(&p, &e, "feat/sibling");
    run_branch_create(&p, &e, "feat/hotfix", None, None, false).unwrap();
    let lt = lifetime::set_worktree_lifetime(
        &r.git_common_dir,
        &wt,
        lifetime::LifetimePolicy::DurationSecs(604_800),
        1_700_000_000,
    )
    .unwrap();
    assert_eq!(lt.updated_at_epoch_secs, 1_700_000_000);
    let held =
        lease::acquire_agent_lease(&r.git_common_dir, &wt, Some("feat/billing"), "owner").unwrap();
    let sibling_held =
        lease::acquire_agent_lease(&r.git_common_dir, &sibling, Some("feat/sibling"), "sibling")
            .unwrap();
    e.lease_owners = Some(held.owner_proof().into());
    dirty(&wt);
    let mut saved = expected(&r, "wt1");
    saved.expected_slot = Some(1);
    saved.expected_lifetime = Some(Some(lt.clone()));
    saved.expected_resources = vec![resource(&wt)];
    saved.must_exist_ignored_paths = vec!["target/cache.bin".into()];
    saved.expected_lease = Some(Some(
        lease::inspect_worktree_lease_readonly(&r.git_common_dir, &wt)
            .unwrap()
            .unwrap()
            .0,
    ));
    let mut sib = expected(&r, "wt2");
    sib.expected_lease = Some(Some(
        lease::inspect_worktree_lease_readonly(&r.git_common_dir, &sibling)
            .unwrap()
            .unwrap()
            .0,
    ));
    let mut x = SevenInvariantExpectations {
        expected_places: vec![saved.clone(), sib],
        forbidden_git_object_substrings: vec![SECRET.to_vec()],
        ..Default::default()
    };
    green(&r, &e, &x);
    let first = run_switch_in_place(&wt, &e, &opts("feat/hotfix", false)).unwrap();
    assert!(first.resource_state_warning.is_some());
    let clean = expected(&r, "wt1");
    x.expected_places[0].expected_index = clean.expected_index.clone();
    x.expected_places[0].expected_oracle = clean.expected_oracle.clone();
    x.expected_shelves = vec![shelf(&r, "feat/billing")];
    green(&r, &e, &x);
    fs::write(r.git_common_dir.join("info/exclude"), ".env.local\n").unwrap();
    fs::write(wt.join(".env.local"), b"collision").unwrap();
    x.expected_places[0].expected_oracle = Some(capture_worktree_oracle(&wt).unwrap());
    assert!(run_switch_in_place(&wt, &e, &opts("feat/billing", false)).is_err());
    green(&r, &e, &x);
    fs::remove_file(wt.join(".env.local")).unwrap();
    fs::write(r.git_common_dir.join("info/exclude"), "").unwrap();
    let second = run_switch_in_place(&wt, &e, &opts("feat/billing", false)).unwrap();
    x.expected_places[0] = saved.clone();
    x.expected_shelves.clear();
    green(&r, &e, &x);
    assert!(matches!(
        run_undo(&wt, &e, &UndoOptions::default()),
        Err(WtError::WorktreeLeased { .. })
    ));
    held.release();
    saved.expected_lease = Some(None);
    x.expected_places[0].expected_lease = Some(None);
    undo(&wt, &e, second.undo_id, false);
    x.expected_places[0].expected_index = clean.expected_index;
    x.expected_places[0].expected_oracle = clean.expected_oracle;
    x.expected_shelves = vec![shelf(&r, "feat/billing")];
    green(&r, &e, &x);
    undo(&wt, &e, first.undo_id, false);
    x.expected_places[0] = saved;
    x.expected_shelves.clear();
    green(&r, &e, &x);
    drop(sibling_held);
}
#[test]
fn p1c_scenario_c_branch_lifecycle_human_cli_table_and_undo_preserve_all_seven_invariants() {
    let (_t, p, e, r) = setup();
    let mut x = SevenInvariantExpectations::default();
    git(&p, &["switch", "-c", "topic"]);
    commit(&p, "topic.txt", "unmerged topic work");
    let oid = git(&p, &["rev-parse", "HEAD"]);
    git(&p, &["switch", "main"]);
    x.must_reach_oids.push(oid);
    let mut ids = vec![];
    for name in ["empty", "target"] {
        ids.push(
            run_branch_create(&p, &e, name, None, None, false)
                .unwrap()
                .undo_id,
        );
        green(&r, &e, &x);
    }
    ids.push(
        run_branch_set_target(&p, &e, "topic", "target", true, false)
            .unwrap()
            .undo_id,
    );
    green(&r, &e, &x);
    ids.push(
        run_branch_adopt(&p, &e, "topic", "main", false, true, false)
            .unwrap()
            .undo_id,
    );
    green(&r, &e, &x);
    let label = doc(&r).places["wt0"].label.clone();
    ids.push(
        run_branch_rename(&p, &e, "target", "renamed", false)
            .unwrap()
            .undo_id,
    );
    green(&r, &e, &x);
    assert_eq!(doc(&r).places["wt0"].label, label);
    assert_eq!(
        doc(&r).branches["refs/heads/topic"].merge_target.as_deref(),
        Some("refs/heads/renamed")
    );
    for a in [
        vec!["branch"],
        vec!["branch", "create", "preview", "--dry-run"],
        vec!["branch", "set-target", "topic", "main", "--dry-run"],
    ] {
        let out = cli(&p, &e, &a);
        for bad in ["Active {", "Deferred {", "RemoteOnly", "refs/heads/"] {
            assert!(!out.contains(bad), "{out}");
        }
        if a.len() == 1 {
            for h in [
                "BRANCH",
                "WHERE",
                "TARGET",
                "STATE",
                "open in wt0",
                "shelved",
            ] {
                assert!(out.contains(h), "{out}");
            }
        }
    }
    assert!(
        matches!(run_branch_delete(&p, &e, "topic", false, false), Err(WtError::SafetyGate { gate, .. }) if gate == "branch-unmerged")
    );
    green(&r, &e, &x);
    let out = cli(&p, &e, &["switch", "topic", "--here"]);
    assert!(out.starts_with("Switched place "));
    green(&r, &e, &x);
    put(&p, ".env.local", "private");
    run_switch_in_place(&p, &e, &opts("main", false)).unwrap();
    green(&r, &e, &x);
    assert!(
        matches!(run_branch_delete(&p, &e, "topic", false, false), Err(WtError::SafetyGate { gate, .. }) if gate == "branch-has-shelf")
    );
    green(&r, &e, &x);
    let deleted = run_branch_delete(&p, &e, "topic", true, false).unwrap();
    assert!(deleted.preserved_shelf_id.is_some());
    green(&r, &e, &x);
    undo(&p, &e, deleted.undo_id, false);
    green(&r, &e, &x);
    for id in ids.into_iter().rev() {
        undo(&p, &e, id, false);
        green(&r, &e, &x);
    }
    assert!(!cli(&p, &e, &["undo", "--list"]).contains("refs/heads/"));
}
#[test]
#[cfg(unix)]
fn p1c_scenario_d_capture_drift_and_interrupted_in_place_switch_recovery_preserve_all_seven_invariants()
 {
    let (_t, p, e, r) = setup();
    resources(&p, &e, &r);
    let wt = add(&p, &e, "feat/billing");
    run_branch_create(&p, &e, "feat/hotfix", None, None, false).unwrap();
    dirty(&wt);
    let before = expected(&r, "wt1");
    let s = ShelfStore::new(&r.git_common_dir);
    let result = s.shelve_worktree_with_hooks(
        &r,
        &wt,
        "feat/billing",
        Some("wt1"),
        true,
        ShelfCaptureHooks {
            before_verify: Some(&|| {
                put(&wt, "base", "mutated-mid-capture\n");
            }),
            ..Default::default()
        },
    );
    assert!(result.unwrap_err().to_string().contains("source_changed"));
    assert_eq!(fs::read_dir(s.shelves_dir()).unwrap().count(), 0);
    put(&wt, "base", "working-v3");
    let mut x = SevenInvariantExpectations {
        expected_places: vec![before.clone()],
        forbidden_git_object_substrings: vec![SECRET.to_vec()],
        ..Default::default()
    };
    x.expected_places[0].expected_resources = vec![resource(&wt)];
    green(&r, &e, &x);
    run_switch_in_place(&wt, &e, &opts("feat/hotfix", false)).unwrap();
    let clean = expected(&r, "wt1");
    x.expected_places[0].expected_index = clean.expected_index.clone();
    x.expected_places[0].expected_oracle = clean.expected_oracle.clone();
    x.expected_shelves = vec![shelf(&r, "feat/billing")];
    green(&r, &e, &x);
    let hook = r.git_common_dir.join("hooks/post-checkout");
    fs::write(&hook, "#!/bin/sh\nc=$(git rev-parse --path-format=absolute --git-common-dir)\nrm -f \"$c/vwt/family.lock\"\nmkdir \"$c/vwt/family.lock\"\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(run_switch_in_place(&wt, &e, &opts("feat/billing", false)).is_err());
    let m = read_pending_in_place_readonly(&r.git_common_dir)
        .unwrap()
        .unwrap();
    assert_eq!(m.phase, PendingInPlacePhase::PublishingMetadata);
    assert!(m.target_shelf_applied);
    assert!(
        matches!(run_branch_create(&wt, &e, "conflict", None, None, false), Err(WtError::SafetyGate { gate, .. }) if gate == "pending-in-place-switch")
    );
    assert!(
        matches!(run_undo(&wt, &e, &UndoOptions::default()), Err(WtError::InvalidInput { reason, .. }) if reason.contains("unfinished in-place switch"))
    );
    fs::remove_dir(r.git_common_dir.join("vwt/family.lock")).unwrap();
    fs::remove_file(hook).unwrap();
    let resumed = run_switch_in_place(&wt, &e, &opts("feat/billing", false)).unwrap();
    assert!(
        read_pending_in_place_readonly(&r.git_common_dir)
            .unwrap()
            .is_none()
    );
    x.expected_places[0].expected_index = before.expected_index;
    x.expected_places[0].expected_oracle = before.expected_oracle;
    x.expected_shelves.clear();
    green(&r, &e, &x);
    undo(&wt, &e, resumed.undo_id, false);
    x.expected_places[0].expected_index = clean.expected_index;
    x.expected_places[0].expected_oracle = clean.expected_oracle;
    x.expected_shelves = vec![shelf(&r, "feat/billing")];
    green(&r, &e, &x);
}

//! Orthogonal perturbations and byte-for-byte nonpublication witnesses.
#[path = "p1b_branch_commands_and_undo.rs"]
mod shared;
use shared::support::*;
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use vibe_wt::family::*;
fn green(r: &RepoContext, e: &WtEnv, x: &SevenInvariantExpectations) {
    verify_seven_invariants(r, e, x).unwrap();
}
fn red(r: &RepoContext, e: &WtEnv, x: &SevenInvariantExpectations, msg: &str) {
    let error = verify_seven_invariants(r, e, x).unwrap_err().to_string();
    assert!(error.contains(msg), "{error}");
}
fn snap(root: &Path) -> BTreeMap<PathBuf, (u32, u8, Vec<u8>)> {
    let mut out = BTreeMap::new();
    for e in fs::read_dir(root).unwrap() {
        let p = e.unwrap().path();
        let m = fs::symlink_metadata(&p).unwrap();
        #[cfg(unix)]
        let mode = {
            use std::os::unix::fs::PermissionsExt;
            m.permissions().mode()
        };
        #[cfg(not(unix))]
        let mode = u32::from(m.permissions().readonly());
        let (kind, bytes) = if m.is_symlink() {
            (
                2,
                fs::read_link(&p)
                    .unwrap()
                    .as_os_str()
                    .as_encoded_bytes()
                    .to_vec(),
            )
        } else if m.is_dir() {
            out.extend(snap(&p));
            (1, vec![])
        } else {
            (0, fs::read(&p).unwrap())
        };
        out.insert(p, (mode, kind, bytes));
    }
    out
}
fn object(p: &Path, bytes: &[u8]) -> String {
    let mut c = Command::new("git")
        .current_dir(p)
        .args(["hash-object", "-w", "--stdin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    c.stdin.take().unwrap().write_all(bytes).unwrap();
    let out = c.wait_with_output().unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap().trim().into()
}
fn base() -> (tempfile::TempDir, PathBuf, WtEnv, RepoContext) {
    let (t, p, mut e, r) = fixture();
    e.home = Some(t.path().join("home"));
    e.xdg_config_home = Some(t.path().join("home/xdg"));
    fs::create_dir_all(e.home.as_ref().unwrap()).unwrap();
    reconcile(&FamilyStore::new(&r.git_common_dir)).unwrap();
    (t, p, e, r)
}
#[test]
fn p1c_validator_performs_zero_writes_to_repo_git_worktrees_and_user_config_with_and_without_shelves()
 {
    let (t, p, e, r) = base();
    let x = SevenInvariantExpectations::default();
    let logs = r.git_common_dir.join("vwt/logs");
    if logs.exists() {
        fs::remove_dir_all(&logs).unwrap();
    }
    let store = ShelfStore::new(&r.git_common_dir);
    assert!(!store.shelves_dir().exists());
    let before = snap(t.path());
    green(&r, &e, &x);
    assert_eq!(snap(t.path()), before);
    put(&p, "private", "private");
    let shelf = store
        .shelve_worktree(&r, &p, "main", Some("wt0"), true)
        .unwrap()
        .unwrap();
    set_branch_shelf_id(
        &FamilyStore::new(&r.git_common_dir),
        "main",
        Some(shelf.shelf_id),
    )
    .unwrap();
    let before = snap(t.path());
    green(&r, &e, &x);
    assert_eq!(snap(t.path()), before);
}
#[test]
fn p1c_orthogonal_negative_controls_prove_each_invariant_1_through_7_detects_its_own_perturbation()
{
    let (t, p, e, r) = base();
    let store = FamilyStore::new(&r.git_common_dir);
    let mut x = SevenInvariantExpectations::default();
    green(&r, &e, &x);
    let oid = git(
        &p,
        &["commit-tree", "HEAD^{tree}", "-p", "HEAD", "-m", "orphan"],
    );
    git(&p, &["update-ref", "refs/heads/tmp-nc1", &oid]);
    x.must_reach_oids = vec![oid.clone()];
    green(&r, &e, &x);
    git(&p, &["update-ref", "-d", "refs/heads/tmp-nc1"]);
    red(&r, &e, &x, "invariant-1: unreachable required commit");
    git(&p, &["update-ref", "refs/vwt/backup/nc1", &oid]);
    green(&r, &e, &x);
    let secret = b"NC2_OBJECT_SECRET_4455";
    x.forbidden_git_object_substrings = vec![secret.to_vec()];
    green(&r, &e, &x);
    object(&p, secret);
    red(&r, &e, &x, "invariant-2: forbidden secret bytes");
    x.forbidden_git_object_substrings.clear();
    green(&r, &e, &x);
    let ss = ShelfStore::new(&r.git_common_dir);
    put(&p, "private", "payload");
    let m = ss
        .shelve_worktree(&r, &p, "main", Some("wt0"), true)
        .unwrap()
        .unwrap();
    set_branch_shelf_id(&store, "main", Some(m.shelf_id.clone())).unwrap();
    x.expected_shelves = vec![ExpectedShelfState {
        branch_full_ref: "refs/heads/main".into(),
        shelf_id: m.shelf_id.clone(),
        expected_staged: vec![],
        expected_working: vec![],
        expected_untracked: vec![(
            "private".into(),
            ExpectedShelfEntry::RegularFile {
                executable: false,
                bytes: b"payload".to_vec(),
            },
        )],
    }];
    green(&r, &e, &x);
    let original = x.expected_shelves[0].expected_untracked[0].1.clone();
    x.expected_shelves[0].expected_untracked[0].1 = ExpectedShelfEntry::RegularFile {
        executable: true,
        bytes: b"payload".to_vec(),
    };
    red(&r, &e, &x, "invariant-2: shelf entry mismatch");
    x.expected_shelves[0].expected_untracked[0].1 = original.clone();
    green(&r, &e, &x);
    x.expected_shelves[0].expected_untracked[0].1 = ExpectedShelfEntry::Symlink {
        target: "payload".into(),
    };
    red(&r, &e, &x, "invariant-2: shelf entry mismatch");
    x.expected_shelves[0].expected_untracked[0].1 = original;
    green(&r, &e, &x);
    let mp = ss.shelves_dir().join(&m.shelf_id).join("manifest.json");
    let bytes = fs::read(&mp).unwrap();
    let mut json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    json["untracked_entries"][0]["entry"]["executable"] = true.into();
    fs::write(&mp, serde_json::to_vec(&json).unwrap()).unwrap();
    red(&r, &e, &x, "invariant-2: shelf entry mismatch");
    fs::write(&mp, bytes).unwrap();
    green(&r, &e, &x);
    commit(&p, "tracked.txt", "base");
    reconcile(&store).unwrap();
    put(&p, "tracked.txt", "staged-v2");
    git(&p, &["add", "tracked.txt"]);
    put(&p, "tracked.txt", "working-v3");
    let idx = capture_index_oracle(&r, &p).unwrap();
    let tree = capture_worktree_oracle(&p).unwrap();
    x.expected_places = vec![ExpectedPlaceState {
        place_id: "wt0".into(),
        expected_index: Some(idx.clone()),
        expected_oracle: Some(tree),
        ..Default::default()
    }];
    green(&r, &e, &x);
    git(&p, &["reset", "-q", "HEAD", "--", "tracked.txt"]);
    red(&r, &e, &x, "invariant-2: index oracle mismatch");
    let ent = &idx.entries[&("tracked.txt".into(), 0)];
    git(
        &p,
        &[
            "update-index",
            "--cacheinfo",
            &ent.mode,
            &ent.oid,
            "tracked.txt",
        ],
    );
    green(&r, &e, &x);
    x.expected_places[0].expected_oracle = None;
    #[cfg(unix)]
    {
        green(&r, &e, &x);
        std::os::unix::fs::symlink("missing_target", p.join("untracked_broken_link")).unwrap();
        red(&r, &e, &x, "invariant-3: dangling symlink");
        fs::remove_file(p.join("untracked_broken_link")).unwrap();
        green(&r, &e, &x);
    }
    fs::create_dir_all(p.join("target")).unwrap();
    put(&p, "target/cache.bin", "cache");
    x.expected_places[0].must_exist_ignored_paths = vec!["target/cache.bin".into()];
    green(&r, &e, &x);
    fs::remove_file(p.join("target/cache.bin")).unwrap();
    red(&r, &e, &x, "invariant-3: missing required ignored path");
    put(&p, "target/cache.bin", "cache");
    green(&r, &e, &x);
    x.expected_places[0].must_exist_ignored_paths = vec!["base".into()];
    red(&r, &e, &x, "invariant-3: path is not git-ignored");
    x.expected_places[0].must_exist_ignored_paths.clear();
    green(&r, &e, &x);
    let wt = t.path().join("wt_nc6");
    git(
        &p,
        &["worktree", "add", "-qb", "external", wt.to_str().unwrap()],
    );
    red(
        &r,
        &e,
        &x,
        "invariant-4: places differ from live Git inventory",
    );
    reconcile(&store).unwrap();
    green(&r, &e, &x);
    x.expected_places[0].expected_slot = Some(0);
    green(&r, &e, &x);
    x.expected_places[0].expected_slot = Some(999);
    red(&r, &e, &x, "invariant-5: slot mismatch");
    x.expected_places[0].expected_slot = Some(0);
    green(&r, &e, &x);
    let held = lease::acquire_agent_lease(&r.git_common_dir, &p, Some("main"), "owner").unwrap();
    let rec = lease::inspect_worktree_lease_readonly(&r.git_common_dir, &p)
        .unwrap()
        .unwrap()
        .0;
    x.expected_places[0].expected_lease = Some(Some(rec.clone()));
    green(&r, &e, &x);
    x.expected_places[0]
        .expected_lease
        .as_mut()
        .unwrap()
        .as_mut()
        .unwrap()
        .acquired_at_epoch_secs += 1;
    red(&r, &e, &x, "invariant-5: lease record mismatch");
    x.expected_places[0].expected_lease = Some(Some(rec));
    green(&r, &e, &x);
    x.expected_places[0].require_sleeping = Some(false);
    green(&r, &e, &x);
    x.expected_places[0].require_sleeping = Some(true);
    red(&r, &e, &x, "invariant-5: sleep state mismatch");
    x.expected_places[0].require_sleeping = Some(false);
    green(&r, &e, &x);
    let lt = lifetime::set_worktree_lifetime(
        &r.git_common_dir,
        &p,
        lifetime::LifetimePolicy::Manual,
        1_700_000_000,
    )
    .unwrap();
    x.expected_places[0].expected_lifetime = Some(Some(lt));
    green(&r, &e, &x);
    let lp = r.git_common_dir.join("vwt/lifetimes.json");
    let saved = fs::read(&lp).unwrap();
    let mut value: serde_json::Value = serde_json::from_slice(&saved).unwrap();
    value["entries"][0]["created_at_epoch_secs"] = 1.into();
    fs::write(&lp, value.to_string()).unwrap();
    red(&r, &e, &x, "invariant-5: lifetime record mismatch");
    fs::write(&lp, saved).unwrap();
    green(&r, &e, &x);
    put(
        &p,
        ".vwt.toml",
        "[[resource]]\nname='db'\nup='true'\ndown='true'\n",
    );
    put(&p, "target/db.state", "running");
    put(&p, "target/db.events", "one up");
    x.expected_places[0].expected_resources = vec![ExpectedResourceObservation {
        name: "db".into(),
        state_file: p.join("target/db.state"),
        expected_state_bytes: b"running".to_vec(),
        events_log_file: p.join("target/db.events"),
        expected_events_bytes: b"one up".to_vec(),
    }];
    green(&r, &e, &x);
    put(&p, "target/db.state", "stopped");
    red(&r, &e, &x, "invariant-5: resource state mismatch");
    put(&p, "target/db.state", "running");
    green(&r, &e, &x);
    put(&p, "target/db.events", "extra down");
    red(&r, &e, &x, "invariant-5: resource invocation log mismatch");
    put(&p, "target/db.events", "one up");
    green(&r, &e, &x);
    put(&wt, "dirty", "retained");
    let dead = lease::acquire_agent_lease(&r.git_common_dir, &wt, None, "probe").unwrap();
    let rec = lease::inspect_worktree_lease_readonly(&r.git_common_dir, &wt)
        .unwrap()
        .unwrap()
        .0;
    let (path, saved) = fs::read_dir(r.git_common_dir.join("vwt/leases"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|s| s == "json"))
        .find_map(|p| {
            let b = fs::read(&p).unwrap();
            (serde_json::from_slice::<lease::AgentLeaseRecord>(&b).unwrap() == rec)
                .then_some((p, b))
        })
        .unwrap();
    dead.release();
    green(&r, &e, &x);
    fs::write(&path, saved).unwrap();
    assert_eq!(
        lease::inspect_worktree_lease_readonly(&r.git_common_dir, &wt).unwrap(),
        Some((rec, false))
    );
    red(&r, &e, &x, "invariant-6: unexpected leak DeadAgentLease");
    let pruned = run_prune(&p, &e, &PruneOptions::default()).unwrap();
    assert_eq!(pruned.dead_agent_leases_reaped, 1);
    assert!(pruned.candidates.is_empty());
    assert!(wt.join("dirty").exists());
    green(&r, &e, &x);
    x.expected_places[0].expected_oracle = Some(capture_worktree_oracle(&p).unwrap());
    green(&r, &e, &x);
    put(&p, "tracked.txt", "Working-v3");
    red(&r, &e, &x, "invariant-7: oracle mismatch");
    put(&p, "tracked.txt", "working-v3");
    green(&r, &e, &x);
    drop(held);
}

#![deny(unsafe_code)]
use serde_json::json;
use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};
use vibe_wt::{
    WtError,
    borrow_guard::*,
    canonicalize_with_parents,
    config::{ApprovalsStore, HooksConfig},
    git::RepoContext,
    hooks::*,
    lease::*,
};

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(dir)
        .args([
            "-c",
            "user.name=Tester",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
fn repository(base: &Path) -> PathBuf {
    let main = canonicalize_with_parents(base).join("wt-main");
    fs::create_dir(&main).unwrap();
    git(&main, &["init", "-b", "main"]);
    git(&main, &["commit", "--allow-empty", "-m", "base"]);
    main
}
fn linked(main: &Path, p: &Path) -> PathBuf {
    git(
        main,
        &[
            "worktree",
            "add",
            "-b",
            p.file_name().unwrap().to_str().unwrap(),
            p.to_str().unwrap(),
        ],
    );
    p.into()
}
fn hook(wt: &Path, command: &str) -> (ApprovedHookPlan, HookContext, PathBuf) {
    let repo = RepoContext::discover(wt).unwrap();
    let common = repo.git_common_dir;
    let mut cfg = HooksConfig::default();
    cfg.post_init.push(command.into());
    let plan = HookPlan::from_hooks(common.to_string_lossy(), &cfg, &[HookPhase::PostInit])
        .approve(&ApprovalsStore::default(), true, false)
        .unwrap();
    let ctx = HookContext {
        repo: repo.repo_name,
        repo_root: repo.repo_root,
        worktree_path: repo.worktree_root.unwrap(),
        branch: "main".into(),
        target_branch: None,
        slot: None,
        port_offset: None,
    };
    (plan, ctx, common)
}
fn bounded_clear(common: &Path, id: &str) {
    let (tx, rx) = std::sync::mpsc::channel();
    let p = common.to_owned();
    let id = id.to_owned();
    std::thread::spawn(move || tx.send(clear_unverified_hook_run(&p, &id)).unwrap());
    rx.recv_timeout(Duration::from_secs(2)).unwrap().unwrap();
}
#[test]
fn l2_nonterminal_held_owner_run_refuses_until_reaped() {
    let tmp = tempfile::tempdir().unwrap();
    let wt_a = repository(tmp.path());
    let common = wt_a.join(".git");
    let cancel = || cancel_worktree_hooks(&common, &wt_a, Duration::ZERO);
    assert_eq!(cancel().unwrap(), CancelWorktreeHooksReport::default());
    assert!(!common.join("vwt").exists());
    let (plan, ctx, _) = hook(&wt_a, "git --version");
    let id = "run-0000000000000001";
    let h = common.join("vwt/hooks");
    let run_dir = h.join("runs").join(id);
    fs::create_dir_all(run_dir.parent().unwrap()).unwrap();
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    let _dir = builder
        .prefix(id)
        .rand_bytes(0)
        .tempdir_in(h.join("runs"))
        .unwrap();
    let status = run_dir.join("status.json");
    let fixture = |state: &str, reaped: Option<bool>| {
        let active = if state == "running" { vec![id] } else { vec![] };
        let index = json!({"schema":1,"worktrees":{(wt_a.to_str().unwrap()):{"latest":id,"active":active,"state":state}}});
        fs::write(h.join("index.json"), serde_json::to_vec(&index).unwrap()).unwrap();
        let mut st = json!({"schema":1,"run_id":id,"worktree":wt_a,"phase":"post_create","digest":"test","state":state,"updated":chrono::Utc::now().timestamp(),"command":0,"lost_bytes":0});
        if let Some(flag) = reaped {
            st["reaped"] = json!(flag);
        }
        fs::write(&status, serde_json::to_vec(&st).unwrap()).unwrap();
    };
    fixture("running", None);
    let owner = File::create(run_dir.join("owner.lock")).unwrap();
    owner.try_lock().unwrap();
    let res = vibe_wt::hooks::cancel_worktree_hooks(&common, &wt_a, std::time::Duration::ZERO);
    assert_eq!(hook_status(&common, Some(id)).unwrap()["state"], "running");
    assert!(res.is_err());
    assert!(run_dir.join("cancel").exists());
    assert!(clear_unverified_hook_run(&common, id).is_err());
    drop(owner);
    bounded_clear(&common, id);
    cancel().unwrap();
    let admit = || plan.dispatch_pipeline(HookPhase::PostInit, &ctx, &common, |_, _| Ok(()));
    for (state, reaped) in [
        ("orphaned", None),
        ("orphaned", Some(false)),
        ("failed", None),
    ] {
        fixture(state, reaped);
        assert!(cancel().is_err());
        assert!(admit().is_err());
        bounded_clear(&common, id);
        cancel().unwrap();
        assert_eq!(hook_status(&common, Some(id)).unwrap()["reaped"], true);
        admit().unwrap();
    }
    for state in ["cancelled", "succeeded"] {
        fixture(state, None);
        cancel().unwrap();
        admit().unwrap();
    }
    fixture("failed", None);
    fs::write(&status, b"not json").unwrap();
    assert!(cancel().is_err());
    assert!(admit().is_err());
    fs::remove_file(&status).unwrap();
    assert!(cancel().is_err());
    assert!(admit().is_err());
}
const WAIT: Duration = Duration::from_secs(8);
struct Cleanup(PathBuf, Vec<PathBuf>);
impl Drop for Cleanup {
    fn drop(&mut self) {
        for p in &self.1 {
            let _ = cancel_worktree_hooks(&self.0, p, WAIT);
        }
    }
}
#[test]
fn l2_live_cancel_worktree_hooks_stops_target_pipeline_and_leaves_other_worktree_running() {
    let t = tempfile::tempdir().unwrap();
    let a = repository(t.path());
    let b = linked(&a, &a.parent().unwrap().join("wt-b"));
    let common = a.join(".git");
    let _cleanup = Cleanup(common.clone(), vec![a.clone(), b.clone()]);
    let launch = |wt: &Path, cmd: &str, wait| {
        let (plan, ctx, c) = hook(wt, cmd);
        launch_pipeline(
            &plan,
            HookPhase::PostInit,
            &ctx,
            &c,
            Path::new(env!("CARGO_BIN_EXE_vwt")),
            wait,
        )
    };
    let first = launch(&a, "sleep 30", false).unwrap();
    let second = launch(&b, "sleep 30", false).unwrap();
    let report = cancel_worktree_hooks(&common, &a, WAIT).unwrap();
    assert_eq!(report.cancelled, [first.clone()]);
    assert_eq!(hook_status(&common, Some(&first)).unwrap()["reaped"], true);
    assert_eq!(
        hook_status(&common, Some(&second)).unwrap()["state"],
        "running"
    );
    assert!(launch(&a, "exit 7", true).is_err());
    let snap = hook_status(&common, None).unwrap();
    let id = snap["worktrees"][a.to_str().unwrap()]["latest"]
        .as_str()
        .unwrap();
    let st = hook_status(&common, Some(id)).unwrap();
    assert_eq!(st["exit_code"], 7);
    assert_eq!(st["reaped"], true);
    cancel_worktree_hooks(&common, &a, WAIT).unwrap();
}
#[test]
fn lease_always_locks_pristine_mutations_blocks_concurrent_agents_and_observes_zero_write() {
    let t = tempfile::tempdir().unwrap();
    let common = t.path();
    let wt = common.join("work");
    fs::create_dir(&wt).unwrap();
    let inspect = || inspect_worktree_lease_readonly(common, &wt).unwrap();
    let agent = || acquire_agent_lease(common, &wt, Some("main"), "worker");
    let mutate = || acquire_mutation_lease_guard(common, &wt, "retry");
    assert_eq!(inspect(), None);
    assert!(!common.join("vwt").exists());
    let guard = mutate().unwrap();
    assert!(matches!(agent(), Err(WtError::WorktreeLeased { .. })));
    assert!(mutate().is_err());
    let lock = fs::read_dir(common.join("vwt/leases"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert_eq!(lock.extension().unwrap(), "lock");
    let json = lock.with_extension("json");
    let same_file = File::open(&lock).unwrap();
    drop(guard);
    let lease = agent().unwrap();
    assert!(same_file.try_lock().is_err());
    let (record, held) = inspect().unwrap();
    assert!(held);
    assert_eq!(record.agent, "worker");
    assert_eq!(record.branch.as_deref(), Some("main"));
    assert!(
        agent()
            .unwrap_err()
            .to_string()
            .contains("vibe agent worker +child")
    );
    assert!(mutate().is_err());
    lease.release();
    assert!(lock.exists());
    assert!(!json.exists());
    fs::write(&json, serde_json::to_vec(&record).unwrap()).unwrap();
    assert_eq!(inspect(), Some((record, false)));
    assert!(json.exists());
    drop(mutate().unwrap());
    assert!(!json.exists());
    fs::remove_dir(&wt).unwrap();
    assert!(agent().is_err());
    drop(mutate().unwrap());
}
fn link(target: impl AsRef<Path>, path: PathBuf) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, path).unwrap();
    #[cfg(windows)]
    std::os::windows::fs::symlink_dir(target, path).unwrap();
}
#[test]
fn c1_queue_resolver_catches_direct_chained_and_alias_forwarded_symlinks_and_rejects_cycles() {
    let t = tempfile::tempdir().unwrap();
    let main = repository(t.path());
    let base = main.parent().unwrap();
    let add = |name: &str| linked(&main, &base.join(name));
    let a = add("wt-a");
    let ab = add("wt-ab");
    let kid = add("wt-a-kid");
    let grand = add("wt-a-grandkid");
    let nested = linked(&main, &main.join("nested-wt"));
    let repo = RepoContext::discover(&main).unwrap();
    let scan = |p: &PathBuf| find_incoming_symlink_borrowers(&repo, std::slice::from_ref(p), &[]);
    assert!(scan(&nested).unwrap().is_empty());
    link("nested-wt/cache", main.join("borrow_nested"));
    let hits = scan(&nested).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].borrower_worktree, main);
    assert_eq!(hits[0].borrower_rel_path, Path::new("borrow_nested"));
    assert_eq!(hits[0].resolved_target, nested.join("cache"));
    link("../wt-a/node_modules", kid.join("node_modules"));
    link("../wt-a-kid/node_modules", grand.join("node_modules"));
    link(a.join("cache"), base.join("alias"));
    link("../alias/sub", kid.join("cache"));
    link(ab.join("cache"), main.join("other"));
    let hits = scan(&a).unwrap();
    assert_eq!(hits.len(), 3);
    for root in [&kid, &grand] {
        assert!(
            hits.iter().any(
                |h| h.borrower_worktree == *root && h.resolved_target == a.join("node_modules")
            )
        );
    }
    assert!(
        hits.iter()
            .any(|h| h.resolved_target == a.join("cache/sub"))
    );
    let err = ensure_no_incoming_symlink_borrowers(&repo, "wt-a", std::slice::from_ref(&a), &[])
        .unwrap_err();
    assert!(err.to_string().contains("re-hydrate"));
    fs::create_dir(kid.join("deep")).unwrap();
    link(a.join("cache"), kid.join("deep/link"));
    fs::write(kid.join(".worktreeinclude"), "deep/link\n*.tmp\n").unwrap();
    assert_eq!(scan(&a).unwrap().len(), 4);
    link("cycle", grand.join("cycle"));
    assert!(scan(&a).unwrap_err().to_string().contains("40 hops"));
}

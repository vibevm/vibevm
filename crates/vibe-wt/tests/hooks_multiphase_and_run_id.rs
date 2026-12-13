use std::{path::Path, process::Command};
use vibe_wt::{
    config::{ApprovalsStore, HooksConfig},
    hooks::{ApprovedHookPlan, HookContext, HookPhase, HookPhase::*, HookPlan},
};

fn approve(key: &str, config: HooksConfig) -> ApprovedHookPlan {
    HookPlan::from_hooks(key, &config, &HookPhase::all())
        .approve(&ApprovalsStore::default(), true, false)
        .unwrap()
}

fn context(path: &Path) -> HookContext {
    HookContext {
        repo: "example".into(),
        repo_root: path.into(),
        worktree_path: path.into(),
        branch: "topic".into(),
        target_branch: Some("main".into()),
        slot: None,
        port_offset: None,
    }
}

#[test]
fn hook_exec_scrubs_inherited_optional_vwt_env() {
    if std::env::var_os("VWT_TEST_ENV_CHILD").is_none() {
        let status = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "hook_exec_scrubs_inherited_optional_vwt_env"])
            .env("VWT_TEST_ENV_CHILD", "1")
            .env("VWT_SLOT", "77")
            .env("VWT_PORT_OFFSET", "7700")
            .env("VWT_TARGET_BRANCH", "stale-branch")
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let cmd = if cfg!(windows) {
        "set VWT_ > vars"
    } else {
        "env | grep '^VWT_' > vars"
    };
    let plan = approve(
        "synthetic",
        HooksConfig {
            pre_switch: vec![cmd.into()],
            ..Default::default()
        },
    );
    plan.run_phase(PreSwitch, &context(dir.path())).unwrap();
    let vars = std::fs::read_to_string(dir.path().join("vars")).unwrap();
    for key in ["VWT_SLOT=", "VWT_PORT_OFFSET="] {
        assert_eq!(vars.lines().find(|line| line.starts_with(key)), None);
    }
    assert!(vars.lines().any(|line| line == "VWT_TARGET_BRANCH=main"));
}

use std::time::{Duration, Instant};
use vibe_wt::{
    RepoContext,
    hooks::{cancel_hook, hook_status, launch_phases_pipeline},
};
const VWT: &str = env!("CARGO_BIN_EXE_vwt");
const PHASES: &[HookPhase] = &[PostInit, PostSwitch];

fn fixture(dir: &Path) -> (RepoContext, HookContext) {
    let git = |args: &str| {
        let status = Command::new("git")
            .current_dir(dir)
            .args(args.split_whitespace())
            .status()
            .unwrap();
        assert!(status.success());
    };
    git("init -q");
    git("-c user.name=test -c user.email=test@example.org commit -qm seed --allow-empty");
    git("worktree add -q --detach sibling");
    let repo = RepoContext::discover(dir).unwrap();
    let ctx = context(repo.worktree_root.as_deref().unwrap());
    (repo, ctx)
}
fn hooks(dir: &Path, action: &str) -> std::process::Output {
    Command::new(VWT)
        .current_dir(dir)
        .args(["hooks", action])
        .output()
        .unwrap()
}

#[test]
fn multiphase_pipeline_preserves_phase_order_and_rejects_nonpost_or_foreign_repo() {
    let d = tempfile::tempdir().unwrap();
    let (repo, ctx) = fixture(d.path());
    let h = &repo.git_common_dir;
    let show = if cfg!(windows) {
        "echo %VWT_HOOK_PHASE%>>order && echo %VWT_HOOK_PHASE%"
    } else {
        "echo $VWT_HOOK_PHASE >> order && echo $VWT_HOOK_PHASE"
    };
    let mut cfg = HooksConfig::default();
    cfg.post_init = vec![show.into()];
    cfg.post_switch = cfg.post_init.clone();
    let plan = approve(h.to_str().unwrap(), cfg.clone());
    cfg.pre_init = vec!["exit 1".into()];
    let other = approve("foreign", cfg);
    for p in [&plan, &other] {
        assert!(p.run_phases(&[PreInit, PostInit], &ctx).is_err());
    }
    let results = other.run_phases(PHASES, &ctx).unwrap();
    let order = std::fs::read_to_string(d.path().join("order")).unwrap();
    assert_eq!(
        order.lines().collect::<Vec<_>>(),
        ["post-init", "post-switch"]
    );
    assert_eq!(results.iter().map(|r| r.phase).collect::<Vec<_>>(), PHASES);
    assert!(
        other
            .dispatch_phases_pipeline(PHASES, &ctx, h, |_, _| panic!())
            .is_err()
    );
    let id = launch_phases_pipeline(&plan, PHASES, &ctx, h, Path::new(VWT), true).unwrap();
    assert_eq!(
        hook_status(h, Some(&id)).unwrap()["phase"],
        "post-init+post-switch"
    );
    let logs = hooks(d.path(), "logs");
    assert!(logs.status.success());
    let text = String::from_utf8(logs.stdout).unwrap();
    assert!(text.find("post-init").unwrap() < text.find("post-switch").unwrap());
    assert!(!hooks(&d.path().join("sibling"), "logs").status.success());
}

#[test]
fn optional_run_id_cancel_targets_live_current_worktree_only() {
    let d = tempfile::tempdir().unwrap();
    let (repo, ctx) = fixture(d.path());
    let h = &repo.git_common_dir;
    let sleep = if cfg!(windows) {
        "ping -n 31 127.0.0.1"
    } else {
        "sleep 30"
    };
    let mut cfg = HooksConfig::default();
    cfg.post_init = vec![sleep.into()];
    let plan = approve(h.to_str().unwrap(), cfg);
    let id = launch_phases_pipeline(&plan, PHASES, &ctx, h, Path::new(VWT), false).unwrap();
    assert!(!hooks(&d.path().join("sibling"), "cancel").status.success());
    assert_eq!(hook_status(h, Some(&id)).unwrap()["state"], "running");
    assert!(hooks(d.path(), "cancel").status.success());
    let deadline = Instant::now() + Duration::from_secs(10);
    while hook_status(h, Some(&id)).unwrap()["state"] != "cancelled" {
        if Instant::now() >= deadline {
            cancel_hook(h, &id).unwrap();
            panic!("cancel timed out");
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    assert!(!hooks(d.path(), "cancel").status.success());
}

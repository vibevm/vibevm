#![deny(unsafe_code)]
use std::{fs, path::Path};
use vibe_wt::{WtEnv, lifetime::cleanup::*, repo_settings::*};
fn fixture() -> (tempfile::TempDir, WtEnv) {
    let dir = tempfile::tempdir().unwrap();
    let mut env = WtEnv::empty();
    env.vibe_settings = Some(dir.path().into());
    (dir, env)
}
fn save(env: &WtEnv, doc: &str) -> Settings {
    fs::write(
        env.vibe_settings.as_ref().unwrap().join("settings.toml"),
        doc,
    )
    .unwrap();
    Settings::load(env).unwrap()
}
// SET-GENERAL-EXTERNAL-WORKTREES
#[test]
fn repo_settings_external_visibility() {
    let (dir, env) = fixture();
    assert!(!Settings::load(&env).unwrap().visible(dir.path(), false));
    for rule in ["show", "hide", "prompt"] {
        let s = save(
            &env,
            &format!("[agents.general.external_worktrees]\nexternal='{rule}'"),
        );
        assert_eq!(s.visible(dir.path(), false), rule != "hide");
        assert!(s.visible(dir.path(), true));
    }
}
// SET-REPO-FORK-SYNC-MODE
#[test]
fn repo_fork_sync() {
    let (_dir, env) = fixture();
    for (mode, action) in [
        ("ask", SyncAction::Prompt),
        ("safe-auto", SyncAction::FastForwardOnly),
        ("off", SyncAction::Skip),
    ] {
        let s = save(&env, &format!("[agents.repo]\nfork_sync_mode='{mode}'"));
        assert_eq!(s.fork_sync(true, true), action);
        assert_ne!(s.fork_sync(true, false), SyncAction::FastForwardOnly);
        assert_eq!(s.fork_sync(false, true), SyncAction::Skip);
    }
}
// SET-REPO-HOOK-AGENT-STARTUP-POLICY
#[test]
fn hook_launch_order() {
    let (_dir, env) = fixture();
    for policy in ["start-immediately", "wait-for-setup"] {
        let s = save(
            &env,
            &format!("[agents.repo]\nhook_agent_startup_policy='{policy}'"),
        );
        assert_eq!(
            s.launch(true, true, false, false).ready,
            policy == "start-immediately"
        );
        assert!(s.launch(false, true, false, false).ready);
    }
}
// SET-REPO-AGENT-WORKSPACE-TRUST
#[test]
fn repo_trust_vetoes() {
    let (_dir, env) = fixture();
    for policy in ["pre-trust", "agent-asks"] {
        let s = save(
            &env,
            &format!("[agents.repo]\nagent_workspace_trust='{policy}'"),
        );
        assert_eq!(
            s.launch(false, true, false, true).request_trust,
            policy == "pre-trust"
        );
        assert!(!s.launch(false, false, true, true).request_trust);
        assert!(!s.launch(false, true, true, false).request_trust);
    }
    assert!(save(&env, "").launch(false, true, true, true).request_trust);
}
// SET-REPO-WINDOWS-PROJECT-RUNTIME
#[test]
fn repo_windows_runtime() {
    let (_dir, env) = fixture();
    for mode in ["inherit-global", "windows-host", "wsl"] {
        let s = save(
            &env,
            &format!(
                "[agents.repo.windows_project_runtime]\nmode='{mode}'\ndistro='Local'\ngit='windows-host'"
            ),
        );
        let args = s.windows_command(Some("Global"), false, "tool").unwrap();
        match mode {
            "windows-host" => assert_eq!(args, ["tool"]),
            "wsl" => {
                assert_eq!(args[2], "Local");
                assert_eq!(s.windows_command(None, true, "git").unwrap(), ["git"]);
            }
            _ => assert_eq!(args[2], "Global"),
        }
    }
}
// SET-REPO-WORKSPACE-CLEANUP-POLICY
#[test]
fn repo_cleanup_override() {
    let (_dir, env) = fixture();
    let c = Candidate {
        id: "item".into(),
        members: vec![Member {
            repo: "a".into(),
            git_verified: true,
            merged: true,
            unchanged: false,
            holds: Default::default(),
        }],
        ..Default::default()
    };
    for off in [false, true] {
        save(
            &env,
            if off {
                "[agents.repo]\nworkspace_cleanup_policy='off'"
            } else {
                ""
            },
        );
        let mut policy = Policy::default();
        policy.global.merged = true;
        let p = policy.with_repository("a", &env).unwrap();
        let v = evaluate_cleanup_plan(std::slice::from_ref(&c), &p, 86_400_000, false);
        assert_eq!(v[0].decision.is_ok(), !off);
    }
}
// SET-REPO-WORKTREE-SHARED-PATHS
#[test]
fn repo_share_plan() {
    let (dir, env) = fixture();
    let target = dir.path().join("target");
    for path in ["assets", "docs/readme", "../escape", ".git/config"] {
        let s = save(
            &env,
            &format!("[agents.repo]\nworktree_shared_paths=['{path}']"),
        );
        let plan = s.shared_paths(dir.path(), &target, true);
        if path.starts_with('.') {
            assert!(plan.is_err());
        } else {
            assert_eq!(plan.unwrap()[0].target, target.join(path));
        }
    }
}
// SET-REPO-PROJECT-MEMBERS
#[test]
fn repo_settings_project_members_order_and_migration() {
    let (dir, env) = fixture();
    let source = dir.path().join("source");
    fs::create_dir(dir.path().join("agents")).unwrap();
    let file = dir.path().join("agents/projects.json");
    fs::write(&file,serde_json::json!({"projects":{},"project_members":[{"source":source,"relative":"legacy"}]}).to_string()).unwrap();
    assert_eq!(
        project_members(&env, dir.path()).unwrap()[0].relative,
        Path::new("legacy")
    );
    assert!(
        !fs::read_to_string(file)
            .unwrap()
            .contains("project_members")
    );
    for first in ["front", "back"] {
        save(
            &env,
            &format!(
                "[agents.repo]\nproject_members=[{{source='{}',relative='{first}'}},{{source='{}',relative='other'}}]",
                source.display(),
                source.display()
            ),
        );
        let m = project_members(&env, dir.path()).unwrap();
        assert_eq!(m[0].relative, Path::new(first));
        assert_eq!(m[1].relative, Path::new("other"));
    }
}

#[test]
#[cfg(unix)]
fn repo_settings_switch_project_folder() {
    let (dir, env) = fixture();
    let repo = dir.path().join("repo");
    let source = dir.path().join("docs");
    fs::create_dir(&source).unwrap();
    assert!(
        std::process::Command::new("git")
            .args(["init", "-q"])
            .arg(&repo)
            .status()
            .unwrap()
            .success()
    );
    save(
        &env,
        &format!(
            "[agents.repo]\nproject_members=[{{source='{}',relative='docs',kind='folder'}}]",
            source.display()
        ),
    );
    let dest = dir.path().join("task");
    let report = vibe_wt::ops_switch::run_switch(
        &repo,
        &env,
        &vibe_wt::SwitchOptions {
            create: true,
            target: "project:feature".into(),
            path: Some(dest.clone()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(report.target_path, dest);
    assert!(dest.join(".task-folder.json").exists());
    assert_eq!(fs::read_link(dest.join("docs")).unwrap(), source);
}

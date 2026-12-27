#![deny(unsafe_code)]

use std::{path::PathBuf, process::Command};
use vibe_wt::{
    WtEnv,
    forge::auth,
    lifetime::cleanup::{Action, Candidate, Hold, Member, Policy, evaluate_cleanup_plan},
    recipe::{Workspace, import, preferences::launch_menu},
};

struct Checkout {
    home: tempfile::TempDir,
    root: PathBuf,
    env: WtEnv,
}

impl Checkout {
    fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        let root = home.path().join("project");
        assert!(
            Command::new("git")
                .args(["init", "-q"])
                .arg(&root)
                .env("HOME", home.path())
                .status()
                .unwrap()
                .success()
        );
        let mut env = WtEnv::empty();
        env.vibe_settings = Some(home.path().join("settings"));
        env.repo_root_hint = Some(root.clone());
        Self { home, root, env }
    }

    fn save(&self, key: &str, value: &str, layer: &str) {
        let out = Command::new(env!("CARGO_BIN_EXE_vibe"))
            .args([
                "prefs",
                "set",
                &format!("agents.repo.{key}"),
                value,
                "--layer",
                layer,
            ])
            .current_dir(&self.root)
            .env("HOME", self.home.path())
            .env("VIBE_SETTINGS", self.env.vibe_settings.as_ref().unwrap())
            .env("VIBE_NO_DEFAULT_REGISTRY", "1")
            .env_remove("VIBE_AGENT_SESSION")
            .env_remove("VIBE_AGENT_TOKEN")
            .env_remove("VIBE_BOT_ID")
            .output()
            .unwrap();
        assert!(out.status.success(), "{key}={value}: {out:?}");
    }

    fn local(&self, key: &str, value: &str) {
        self.save(key, value, "L3");
    }

    fn workspace(&self) -> Workspace {
        import::effective(&self.root, &self.env).unwrap().unwrap()
    }

    fn companion(&self, id: &str) -> String {
        self.workspace()
            .companions
            .into_iter()
            .find(|c| c.id == id)
            .unwrap()
            .script
    }
}

#[test]
fn lifecycle_setup_selection() {
    let repo = Checkout::new();
    // SET-REPO-YAML-SCRIPTS
    for script in ["shared-a", "shared-b"] {
        repo.local("yaml_scripts", &format!("{{setup=['{script}']}}"));
        assert_eq!(repo.workspace().lifecycle.setup, [script]);
    }
    repo.local("hook_command_source_policy", "local-only");
    // SET-REPO-HOOK-LOCAL-SCRIPTS
    for script in ["local-a", "local-b"] {
        repo.local("hook_local_scripts", &format!("{{setup=['{script}']}}"));
        assert_eq!(repo.workspace().lifecycle.setup, [script]);
    }
    // SET-REPO-HOOK-COMMAND-SOURCE-POLICY
    repo.local("hook_command_source_policy", "shared-only");
    assert_eq!(repo.workspace().lifecycle.setup, ["shared-b"]);
    repo.local("hook_command_source_policy", "run-both");
    assert_eq!(repo.workspace().lifecycle.setup, ["shared-b", "local-b"]);
    // SET-REPO-HOOK-SETUP-RUN-POLICY
    repo.local("hook_setup_run_policy", "skip-by-default");
    assert!(repo.workspace().lifecycle.setup.is_empty());
    repo.local("hook_setup_run_policy", "run-by-default");
    assert_eq!(repo.workspace().lifecycle.setup, ["shared-b", "local-b"]);
}

#[test]
fn companion_and_tab_selection() {
    let repo = Checkout::new();
    // SET-REPO-YAML-COMMANDS
    for script in ["cargo check", "cargo test"] {
        repo.local(
            "yaml_commands",
            &format!("[{{name='verify',command='{script}'}}]"),
        );
        assert_eq!(repo.companion("verify"), script);
    }
    // SET-REPO-YAML-ISSUE-COMMAND
    for script in ["issue list", "issue view"] {
        repo.local("yaml_issue_command", script);
        assert_eq!(repo.companion("issue"), script);
    }
    // SET-REPO-YAML-DEFAULT-TABS
    for script in ["show logs", "show status"] {
        repo.local(
            "yaml_default_tabs",
            &format!("[{{title='Inspect',command='{script}'}}]"),
        );
        let menu = launch_menu(&repo.root, &repo.env).unwrap();
        let id = menu.tabs[0].0.companion_id.as_deref().unwrap();
        assert_eq!(repo.companion(id), script);
    }
}

#[test]
fn private_account_overrides_host_binding() {
    let repo = Checkout::new();
    let project = auth::remote("https://github.com/group/project.git", &repo.env).unwrap();
    let accounts = ["host", "personal", "work"].map(|name| auth::Account {
        host: "github.com".into(),
        name: name.into(),
        login: name.into(),
        method: auth::Method::Browser,
        scopes: vec![],
        available: true,
    });
    // SET-REPO-GITHUB-ACCOUNT
    for (layer, name) in [("L1", "host"), ("L3", "personal"), ("L3", "work")] {
        repo.save(
            "github_account",
            &format!("{{host='github.com',repo='group/project',sign_in='{name}'}}"),
            layer,
        );
        assert_eq!(
            project
                .select("local", &auth::bindings(&repo.env).unwrap(), &accounts)
                .unwrap()
                .account(),
            name
        );
    }
}

#[test]
fn private_cleanup_replaces_host_retention() {
    let repo = Checkout::new();
    let id = repo.root.to_str().unwrap();
    let candidate = Candidate {
        id: "local:test".into(),
        enclosing: None,
        siblings: vec![],
        members: vec![Member {
            repo: id.into(),
            git_verified: true,
            merged: true,
            unchanged: false,
            holds: Default::default(),
        }],
        created_ms: 0,
        active_ms: 0,
        automation: false,
        bot: false,
        worker: false,
    };
    let decision = || {
        let mut host = Policy::default();
        host.global.merged = true;
        let policy = host.with_repository(id, &repo.env).unwrap();
        evaluate_cleanup_plan(
            std::slice::from_ref(&candidate),
            &policy,
            3 * 86_400_000,
            false,
        )
        .remove(0)
        .decision
    };
    // SET-REPO-WORKSPACE-CLEANUP-POLICY
    let key = "workspace_cleanup_policy";
    assert_eq!(decision(), Ok(Action::Delete));
    repo.local(key, "off");
    assert_eq!(decision(), Err(Hold::Disabled));
    for (days, expected) in [(4, Err(Hold::Unmatched)), (3, Ok(Action::Delete))] {
        repo.local(key, &format!("{{merged=false, unchanged={{enabled=false,after_days=1}}, inactive={{enabled=true,after_days={days}}}, automation_runs=false, orchestration_workers=false, bot_workspaces=false, keep_ignored_files='uncommitted'}}"));
        assert_eq!(decision(), expected);
    }
}

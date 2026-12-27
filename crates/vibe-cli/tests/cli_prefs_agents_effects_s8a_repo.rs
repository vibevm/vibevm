#![deny(unsafe_code)]

use std::{fs, path::PathBuf, process::Command};
use vibe_agents::trust::Request;
use vibe_wt::{
    WtEnv,
    forge::auth,
    recipe::{preferences::launch_menu, task},
    repo_settings::Settings,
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
        fs::create_dir(&root).unwrap();
        let mut env = WtEnv::empty();
        env.vibe_settings = Some(home.path().join("settings"));
        env.repo_root_hint = Some(root.clone());
        let repo = Self { home, root, env };
        repo.run("git", &["init", "-q", "-b", "main"]);
        repo
    }

    fn run(&self, program: &str, args: &[&str]) {
        let out = Command::new(program)
            .args(args)
            .current_dir(&self.root)
            .env("HOME", self.home.path())
            .env("USERPROFILE", self.home.path())
            .env("XDG_CONFIG_HOME", self.home.path().join("config"))
            .env("VIBE_SETTINGS", self.env.vibe_settings.as_ref().unwrap())
            .env("VIBE_NO_DEFAULT_REGISTRY", "1")
            .env_remove("VIBE_AGENT_SESSION")
            .env_remove("VIBE_AGENT_TOKEN")
            .env_remove("VIBE_BOT_ID")
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
    }

    fn save(&self, key: &str, value: &str, layer: &str) {
        self.run(
            env!("CARGO_BIN_EXE_vibe"),
            &[
                "prefs",
                "set",
                &format!("agents.{key}"),
                value,
                "--layer",
                layer,
            ],
        );
    }
}

// witness: SET-REPO-AGENT-WORKSPACE-TRUST
#[test]
fn repo_policy_controls_pi_launch_approval() {
    let repo = Checkout::new();
    repo.save("workspace_trust", "ask", "L1");
    for (policy, expected) in [("pre-trust", vec!["--approve"]), ("agent-asks", vec![])] {
        repo.save("repo.agent_workspace_trust", policy, "L1");
        let settings = Settings::for_checkout(&repo.env, &repo.root).unwrap();
        let plan = settings.launch(false, true, false, true);
        let prepared = Request {
            agent: "pi",
            workspace: &repo.root,
            fresh: true,
            global: true,
            repo: Some(plan.request_trust),
            ssh: false,
            qwen_rules: None,
            codex_candidate: false,
        }
        .prepare(&[])
        .unwrap();
        assert_eq!(prepared.args, expected);
    }
}

// witness: SET-REPO-YAML-DEFAULT-TABS
#[test]
fn startup_command_changes_launch_menu_and_companion() {
    let repo = Checkout::new();
    for (name, color, command) in [
        ("Build", "#abc", "cargo build"),
        ("Test", "#123456", "cargo test"),
    ] {
        repo.save(
            "repo.yaml_default_tabs",
            &format!("[{{title='{name}',color='{color}',command='{command}'}}]"),
            "L3",
        );
        let menu = launch_menu(&repo.root, &repo.env).unwrap();
        assert_eq!(menu.tabs.len(), 1);
        let (tab, tint) = &menu.tabs[0];
        assert_eq!(tab.title, name);
        assert_eq!(tint.as_deref(), Some(color));
        let workspace = vibe_wt::recipe::import::effective(&repo.root, &repo.env)
            .unwrap()
            .unwrap();
        let companion = workspace
            .companions
            .iter()
            .find(|c| Some(&c.id) == tab.companion_id.as_ref())
            .unwrap();
        assert_eq!(companion.script, command);
    }
}

// witness: SET-REPO-YAML-WORKTREE-DEFAULTS
#[test]
fn materialized_worktrees_receive_only_selected_untracked_file() {
    let repo = Checkout::new();
    repo.run(
        "git",
        &[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "commit",
            "--allow-empty",
            "-m",
            "test: fixture",
        ],
    );
    for name in ["alpha", "beta"] {
        fs::write(repo.root.join(name), name).unwrap();
    }
    let member = task::Member {
        source: repo.root.clone(),
        relative: "project".into(),
        base: None,
        folder: false,
    };
    for (selected, excluded) in [("alpha", "beta"), ("beta", "alpha")] {
        repo.save(
            "repo.yaml_worktree_defaults",
            &format!("{{untracked_includes=['{selected}']}}"),
            "L3",
        );
        let dest = repo.home.path().join(selected);
        let folder = task::materialize(&dest, selected, std::slice::from_ref(&member)).unwrap();
        let path = &folder.members[0].path;
        assert_eq!(fs::read_to_string(path.join(selected)).unwrap(), selected);
        assert!(!path.join(excluded).try_exists().unwrap());
    }
}

// witness: SET-REPO-GITHUB-ACCOUNT
#[test]
fn private_sign_in_changes_selected_forge_account() {
    let repo = Checkout::new();
    let project = auth::remote("https://github.com/team/docs.git", &repo.env).unwrap();
    let accounts = ["personal", "work"].map(|name| auth::Account {
        host: "github.com".into(),
        name: name.into(),
        login: name.into(),
        method: auth::Method::Browser,
        scopes: vec![],
        available: true,
    });
    for (layer, name) in [("L1", "personal"), ("L3", "work"), ("L3", "personal")] {
        repo.save(
            "repo.github_account",
            &format!("{{host='github.com',repo='team/docs',sign_in='{name}'}}"),
            layer,
        );
        let bindings = auth::bindings(&repo.env).unwrap();
        assert_eq!(
            project
                .select("local", &bindings, &accounts)
                .unwrap()
                .account(),
            name
        );
    }
}

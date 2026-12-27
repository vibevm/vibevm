#![deny(unsafe_code)]
use std::{fs, path::PathBuf, process::Command};
use vibe_agents::chat::view_bridge;
use vibe_wt::{WtEnv, forge::workspace, ops_remove, ops_switch};

struct Fixture {
    home: tempfile::TempDir,
    root: PathBuf,
    settings: PathBuf,
    env: WtEnv,
}
impl Fixture {
    fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        let root = home.path().canonicalize().unwrap().join("project");
        fs::create_dir(&root).unwrap();
        let settings = home.path().join("settings");
        let mut env = WtEnv::empty();
        env.vibe_settings = Some(settings.clone());
        env.home = Some(home.path().to_owned());
        env.offline = true;
        let f = Self {
            home,
            root,
            settings,
            env,
        };
        f.git(&["init", "-q", "-b", "main"]);
        f.git(&[
            "-c",
            "user.email=test@example.org",
            "-c",
            "user.name=Tester",
            "commit",
            "-qm",
            "initial",
            "--allow-empty",
        ]);
        f
    }
    fn git(&self, args: &[&str]) -> String {
        let out = Command::new("git")
            .args(args)
            .current_dir(&self.root)
            .env("HOME", self.home.path())
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap().trim().into()
    }
    fn save(&self, key: &str, value: &str) {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_vibe"));
        cmd.args(["prefs", "set", &format!("agents.{key}"), value]);
        if key.starts_with("repo.") {
            cmd.args(["--layer", "L3"]);
        }
        let out = cmd
            .current_dir(&self.root)
            .env("HOME", self.home.path())
            .env("VIBE_SETTINGS", &self.settings)
            .env("VIBE_NO_DEFAULT_REGISTRY", "1")
            .env_remove("VIBE_AGENT_SESSION")
            .env_remove("VIBE_AGENT_TOKEN")
            .env_remove("VIBE_BOT_ID")
            .output()
            .unwrap();
        assert!(out.status.success(), "{key}={value}: {out:?}");
    }
}

#[test]
fn forge_preview_uses_saved_recipes_without_writing() {
    let f = Fixture::new();
    f.git(&[
        "remote",
        "add",
        "origin",
        "https://github.com/example/demo.git",
    ]);
    fs::write(f.root.join("hello.txt"), "hello\npassword=hidden\n").unwrap();
    f.git(&["add", "hello.txt"]);
    let index = f.git(&["diff", "--cached"]);
    let preview = || {
        let l1 =
            toml::from_str(&fs::read_to_string(f.settings.join("settings.toml")).unwrap()).unwrap();
        let raw = vibe_settings::loader::LayeredRaw {
            l1,
            l3: toml::from_str(
                &fs::read_to_string(f.root.join(".vibe/settings.local.toml")).unwrap_or_default(),
            )
            .unwrap(),
            ..Default::default()
        };
        let prefs = vibe_settings::agents::AgentSettings::resolve_checked(&raw)
            .unwrap()
            .values["git"]
            .clone()
            .try_into()
            .unwrap();
        workspace::proposal(&f.root, &prefs, Some("main")).unwrap()
    };
    // SET-GIT-AI-ACTIONS-ENABLED / SET-GIT-AI-ACTION-RECIPES
    f.save("git.ai_actions_enabled", "true");
    for prefix in ["One", "Two"] {
        f.save("git.ai_action_recipes",&r#"{target="local",model="m",prompts={pr="Title: PREFIX {{base}}",commit="PREFIX {{branch}} {{patch}}"}}"#.replace("PREFIX",prefix));
        let plan = preview();
        assert!(
            plan.summary(false)
                .contains(&format!("PR [m]: {prefix} main"))
        );
        let prompt = plan.commit_recipe.unwrap().unwrap().prompt;
        assert!(
            prompt.contains("hello.txt")
                && prompt.contains("[redacted]")
                && !prompt.contains("hidden"),
            "{prompt}"
        );
        assert!(plan.form.body.is_empty());
    }
    f.save("git.ai_actions_enabled", "false");
    let plan = preview();
    assert!(plan.recipe.unwrap().is_none() && plan.commit_recipe.unwrap().is_none());
    assert_eq!(f.git(&["diff", "--cached"]), index);
}

#[test]
fn claude_view_uses_pty_owned_overlay() {
    let f = Fixture::new();
    let state = f.home.path().join("state");
    let launch = || view_bridge::configured(&f.settings.join("settings.toml"), &state, true, true);
    // SET-AGENTS-CLAUDE-SUBAGENT-NAVIGATION
    f.save("status_hooks", "true");
    f.save("claude_subagent_navigation", "false");
    assert!(launch().is_none());
    f.save("claude_subagent_navigation", "true");
    let view = launch().unwrap();
    let mut args = vec![];
    view.attach(&mut args);
    assert_eq!(
        args,
        ["--plugin-dir", state.join("agent-view").to_str().unwrap()]
    );
    let row = serde_json::json!({"provider":"claude","tab_id":"local:abc","id":"local:abc","revision":3,"subagent":"child"});
    view.register_pty(&row).unwrap();
    let data: serde_json::Value =
        serde_json::from_slice(&fs::read(state.join("agent-view-abc.json")).unwrap()).unwrap();
    assert_eq!(data["local:abc"]["subagent"], "child");
    f.save("status_hooks", "false");
    assert!(launch().is_none());
}

#[test]
fn checkout_veto_precedes_hook_execution() {
    let f = Fixture::new();
    let opts = ops_switch::InitOptions {
        yes: true,
        ..Default::default()
    };
    let init = || ops_switch::run_init(&f.root, &f.env, &opts);
    fs::write(
        f.root.join(".vwt.toml"),
        "[hooks]\npost_init=['echo done > ran']\n",
    )
    .unwrap();
    f.save("repo.yaml_scripts", "{setup=['shared']}");
    f.save("repo.hook_local_scripts", "{init=['local']}");
    // SET-REPO-HOOK-SETUP-RUN-POLICY / SET-REPO-HOOK-COMMAND-SOURCE-POLICY
    f.save("repo.hook_setup_run_policy", "ask");
    f.save("repo.hook_command_source_policy", "shared-only");
    let err = init().unwrap_err().to_string();
    assert!(err.contains("setup requires explicit run policy"), "{err}");
    assert!(!f.root.join("ran").exists());
    f.save("repo.hook_command_source_policy", "local-only");
    init().unwrap();
    assert!(f.root.join("ran").exists());
    f.save("repo.hook_command_source_policy", "shared-only");
    f.save("repo.hook_setup_run_policy", "skip-by-default");
    init().unwrap();
}

fn task_fixture() -> (Fixture, PathBuf) {
    let f = Fixture::new();
    let docs = f.home.path().join("docs");
    fs::create_dir(&docs).unwrap();
    fs::write(docs.join("note"), "loose").unwrap();
    fs::create_dir_all(&f.settings).unwrap();
    fs::write(
        f.settings.join("settings.toml"),
        format!(
            "[agents.repo]\nproject_members=[{{source='{}'}},{{source='{}',kind='folder'}}]",
            f.root.display(),
            docs.display()
        ),
    )
    .unwrap();
    let dest = f.home.path().join("task");
    ops_switch::run_switch(
        &f.root,
        &f.env,
        &ops_switch::SwitchOptions {
            target: "project:feature".into(),
            create: true,
            path: Some(dest.clone()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(fs::read_to_string(dest.join("note")).unwrap(), "loose");
    (f, dest)
}

fn teardown(
    f: &Fixture,
    dest: &std::path::Path,
    yes: bool,
    apply: Option<String>,
) -> vibe_wt::WtResult<ops_remove::RemoveReport> {
    ops_remove::run_remove(
        &f.root,
        &f.env,
        &ops_remove::RemoveOptions {
            yes,
            apply,
            target: Some(dest.display().to_string()),
            ..Default::default()
        },
    )
}

#[test]
fn task_teardown_preserves_dirty_work_and_retains_branches() {
    let (f, dest) = task_fixture();
    f.save("workspaces.skip_delete_confirm", "true");
    let remove = || teardown(&f, &dest, false, None);
    let path = dest.join(".task-folder.json");
    let original = fs::read(&path).unwrap();
    fs::write(&path, "{}").unwrap();
    assert!(
        remove()
            .unwrap_err()
            .to_string()
            .contains("manifest changed")
    );
    fs::write(path, original).unwrap();
    let dirty = dest.join("project/work");
    fs::write(&dirty, "work").unwrap();
    assert!(remove().is_err() && dirty.exists());
    fs::remove_file(dirty).unwrap();
    let report = remove().unwrap();
    assert!(!report.branch_deleted && !dest.join("project").exists());
    assert_eq!(
        f.git(&["rev-parse", "feature"]),
        f.git(&["rev-parse", "main"])
    );
    assert!(dest.join("note").exists());
}

#[test]
fn task_teardown_requires_current_preview_even_with_yes() {
    let (f, dest) = task_fixture();
    let cli = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_vibe"))
            .current_dir(&f.root)
            .env("HOME", f.home.path())
            .env("VIBE_SETTINGS", &f.settings)
            .env("VIBE_NO_DEFAULT_REGISTRY", "1")
            .args(["--json", "wt", "remove"])
            .arg(&dest)
            .args(args)
            .output()
            .unwrap()
    };
    let preview = cli(&["--dry-run"]);
    assert!(preview.status.success(), "{preview:?}");
    let plan: serde_json::Value = serde_json::from_slice(&preview.stdout).unwrap();
    let hash = plan["plan_hash"].as_str().unwrap();
    assert_eq!(hash.len(), 64);
    for yes in [false, true] {
        let error = teardown(&f, &dest, yes, None).unwrap_err().to_string();
        assert!(error.contains(&format!("--apply {hash}")), "{error}");
    }
    assert!(!cli(&["--apply", "stale"]).status.success());
    assert!(dest.join("project/.git").exists());
    let out = cli(&["--apply", hash]);
    assert!(out.status.success(), "{out:?}");
    assert!(!dest.join("project").exists());
}

#[test]
fn detached_teardown_refuses_paused_work_and_preserves_unpublished_commit() {
    let (f, dest) = task_fixture();
    let checkout = dest.join("project");
    let path = checkout.to_str().unwrap();
    let err = teardown(&f, &dest, false, None).unwrap_err().to_string();
    let stale = err.split_once("--apply ").unwrap().1[..64].to_owned();
    f.git(&["-C", path, "checkout", "--detach"]);
    f.git(&[
        "-C",
        path,
        "-c",
        "user.email=test@example.org",
        "-c",
        "user.name=Tester",
        "commit",
        "--allow-empty",
        "-qm",
        "local",
    ]);
    let oid = f.git(&["-C", path, "rev-parse", "HEAD"]);
    let name = format!(
        "detached-project-{}",
        f.git(&["-C", path, "rev-parse", "--short", "HEAD"])
    );
    assert!(teardown(&f, &dest, false, Some(stale)).is_err());
    f.save("workspaces.skip_delete_confirm", "true");
    let remove = || teardown(&f, &dest, false, None);
    let paused =
        PathBuf::from(f.git(&["-C", path, "rev-parse", "--absolute-git-dir"])).join("rebase-merge");
    fs::create_dir(&paused).unwrap();
    assert!(remove().unwrap_err().to_string().contains("busy companion"));
    fs::remove_dir(paused).unwrap();
    assert!(f.git(&["branch", "--list", &name]).is_empty());
    f.git(&["branch", &name, "main"]);
    let err = remove().unwrap_err().to_string();
    assert!(err.contains(&format!("git branch {name} {oid}")), "{err}");
    assert_eq!(f.git(&["-C", path, "rev-parse", "HEAD"]), oid);
    f.git(&["branch", "-d", &name]);
    remove().unwrap();
    assert_eq!(f.git(&["rev-parse", &name]), oid);
    assert!(!checkout.exists());
}

#[test]
fn detached_teardown_skips_commits_already_on_a_branch() {
    let (f, dest) = task_fixture();
    f.save("workspaces.skip_delete_confirm", "true");
    f.git(&[
        "-C",
        dest.join("project").to_str().unwrap(),
        "checkout",
        "--detach",
    ]);
    teardown(&f, &dest, false, None).unwrap();
    assert!(f.git(&["branch", "--list", "detached-*"]).is_empty());
}

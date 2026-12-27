#![deny(unsafe_code)]
use std::{env, fs, path::Path, process::Command};
use vibe_agents::{
    accounts::placement::Placement,
    remote::{
        Caller,
        ssh::{Client, Mode, Platform, Target},
    },
};
use vibe_settings::{agents::AgentSettings, loader::LayeredRaw};
use vibe_wt::{
    forge::{preferences::Destination, workspace},
    repo_settings::SyncAction,
};

fn isolated(name: &str, run: impl FnOnce()) {
    if env::var("J6_CHILD").as_deref() == Ok(name) {
        run();
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let repo = root.join("project");
    fs::create_dir(&repo).unwrap();
    let out = Command::new(env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        .current_dir(repo)
        .env("J6_CHILD", name)
        .env("VIBE_SFTP_BINARY", "env-sftp")
        .env("HOME", &root)
        .env("USERPROFILE", &root)
        .env("XDG_CONFIG_HOME", root.join("config"))
        .env("VIBE_SETTINGS", root.join("settings"))
        .env("VIBE_NO_DEFAULT_REGISTRY", "1")
        .env_remove("VIBE_AGENT_SESSION")
        .env_remove("VIBE_AGENT_TOKEN")
        .env_remove("VIBE_BOT_ID")
        .env_remove("VIBE_AGENTS_STATE_DIR")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("CODEX_HOME")
        .output()
        .unwrap();
    assert!(
        out.status.success() && String::from_utf8_lossy(&out.stdout).contains("1 passed"),
        "{out:?}"
    );
}
fn save(key: &str, value: &str) {
    let out = Command::new(env!("CARGO_BIN_EXE_vibe"))
        .args(["prefs", "set", &format!("agents.{key}"), value])
        .output()
        .unwrap();
    assert!(out.status.success(), "{key}: {out:?}");
}
fn settings() -> std::path::PathBuf {
    Path::new(&env::var_os("VIBE_SETTINGS").unwrap()).join("settings.toml")
}
#[test]
fn saved_tunnels() {
    isolated("saved_tunnels", || {
        let client = Client {
            platform: Platform::Linux,
            reuse: None,
            state: env::current_dir().unwrap(),
            targets: [(
                "box".into(),
                Target {
                    destination: "box".into(),
                    unclaimed_hostname: None,
                    port: None,
                    identity_file: None,
                    jump: None,
                },
            )]
            .into(),
        };
        let plan = |caller, mode| client.plan("box", caller, mode, "requested".into());
        let path = env::current_dir().unwrap().join("configured-sftp");
        save("ssh.native_sftp_binary", path.to_str().unwrap());
        assert_eq!(
            plan(Caller::Person, Mode::Sftp).unwrap().program,
            "env-sftp"
        );
        for key in ["local_bind", "remote_host", "bind", "host"] {
            for host in ["0.0.0.0", "[::]", "10.0.0.5", "db.internal", "127.0.0.1:42"] {
                let prefs = serde_json::json!({"ssh":{"port_forwards":[{"target":"box","local":9000,"remote":80,(key):host}]}});
                assert!(matches!(
                    client.forwards(&prefs, "box", Caller::Person),
                    Err(vibe_agents::remote::Refusal::Invalid)
                ));
            }
        }
        for port in [9000, 9001] {
            save(
                "ssh.port_forwards",
                &format!(
                    r#"[{{target="box",local={port},remote=80,remote_host="[::1]"}},{{target="box",local=9010,remote=81}},{{target="other",local=9040,remote=82}}]"#
                ),
            );
            let spec = plan(Caller::Person, Mode::SavedForwards).unwrap();
            assert_eq!(spec.launch_token, "requested");
            assert_eq!(
                spec.args
                    .windows(2)
                    .filter(|a| a[0] == "-L")
                    .map(|a| a[1].clone())
                    .collect::<Vec<_>>(),
                [
                    format!("127.0.0.1:{port}:localhost:80"),
                    "127.0.0.1:9010:127.0.0.1:81".into()
                ]
            );
            assert!(plan(Caller::Agent, Mode::SavedForwards).is_err());
            assert!(
                !plan(Caller::Person, Mode::Managed)
                    .unwrap()
                    .args
                    .contains(&"-L".into())
            );
        }
    });
}
#[cfg(unix)]
#[test]
fn history_launch() {
    isolated("history_launch", || {
        use vibe_agents::{
            Tier1Agent::Codex,
            catalog::{
                launch::{Request, plan},
                preflight::{Check, Verdict},
            },
        };
        let check = Check {
            agent: Codex,
            status: Verdict::Ready,
            executable: Some("codex".into()),
            version: None,
            minimum_version: None,
            model_flag: true,
        };
        let launch = || {
            let launch = plan(
                &check,
                env::current_dir().unwrap(),
                &Request::default(),
                None,
            )
            .unwrap();
            Path::new(&launch.spec.env["CODEX_HOME"]).join("sessions")
        };
        let system = env::home_dir().unwrap().join(".codex/sessions");
        fs::create_dir_all(&system).unwrap();
        let mut previous = None;
        for name in ["first", "second"] {
            save("accounts.active_codex", name);

            save("codex_share_history", "false");
            let sessions = launch();
            assert!(!sessions.exists());
            let shared = sessions
                .parent()
                .unwrap()
                .parent()
                .unwrap()
                .join(".shared-sessions");
            save("codex_share_history", "true");
            assert_eq!(launch().read_link().unwrap(), shared);
            assert_ne!(shared, system);
            if let Some(first) = previous.replace(shared.clone()) {
                assert_eq!(shared, first);
            }
            save("codex_share_history", "false");
            assert_eq!(launch().read_link().unwrap(), shared);
        }
    });
}
#[test]
fn windows_history_source() {
    isolated("windows_history_source", || {
        let installed = ["Debian".into(), "Ubuntu".into()];
        save(
            "codex_session_source_home",
            r#"{wsl={Debian="/home/a",Ubuntu="/home/b"}}"#,
        );
        let host = env::current_dir().unwrap().join("host");
        let source = || {
            Placement::read(&settings())
                .session_source(&installed, &host)
                .unwrap()
        };
        save("accounts.windows_location", "host");
        assert_eq!(source(), host);
        save("accounts.windows_location", "wsl");
        for (name, user) in [("Debian", "a"), ("Ubuntu", "b")] {
            save("accounts.windows_wsl_distro", name);
            assert_eq!(
                source().to_string_lossy(),
                format!(r"\\wsl.localhost\{name}\home\{user}")
            );
        }
    });
}
fn git(args: &[&str]) -> String {
    let out = Command::new("git")
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap().trim().into()
}
#[test]
fn account_binding_scope() {
    isolated("account_binding_scope", || {
        use vibe_wt::forge::{ForgeError, ReqwestTransport};
        git(&["init", "-b", "main"]);
        git(&["commit", "--allow-empty", "-m", "initial"]);
        git(&[
            "remote",
            "add",
            "origin",
            "https://github.com/group/project.git",
        ]);
        let http = ReqwestTransport::routed(|_| Err(ForgeError::Transport));
        for (repo, bound) in [("group/project", true), ("other/project", false)] {
            save(
                "repo.github_account",
                &format!(r#"{{host="github.com",repo="{repo}",sign_in="personal"}}"#),
            );
            let result = workspace::refresh(&env::current_dir().unwrap(), false, &http, |_| {});
            assert_eq!(
                result == Err(ForgeError::ChooseAccount),
                bound,
                "{result:?}"
            );
        }
    });
}
#[test]
fn forge_proposal() {
    isolated("forge_proposal", || {
        git(&["init", "-b", "main"]);
        git(&[
            "remote",
            "add",
            "origin",
            "https://github.com/fork/project.git",
        ]);
        git(&[
            "remote",
            "add",
            "upstream",
            "https://github.com/group/project.git",
        ]);
        fs::create_dir(".github").unwrap();
        fs::write(".github/pull_request_template.md", "Checklist").unwrap();
        fs::write(".gitignore", ".vibe/\n").unwrap();
        git(&["add", "."]);
        git(&["commit", "-m", "base"]);
        git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
        git(&["switch", "-c", "topic"]);
        git(&["commit", "--allow-empty", "-m", "next"]);
        git(&["update-ref", "refs/remotes/upstream/main", "HEAD"]);
        let before = git(&["rev-parse", "main"]);
        for enabled in [false, true] {
            for key in [
                "pr_default_draft",
                "pr_default_open_after_create",
                "pr_default_use_template",
                "update_local_base_branch",
                "ai_actions_enabled",
            ] {
                save(&format!("git.{key}"), &enabled.to_string());
            }
            save(
                "git.ai_action_recipes",
                r#"{target="codex",model="local",prompts={pr="{{branch}} to {{base}}"}}"#,
            );
            save(
                "repo.fork_sync_mode",
                if enabled { "safe-auto" } else { "off" },
            );
            let layer =
                |file| toml::from_str(&fs::read_to_string(file).unwrap_or_default()).unwrap();
            let raw = LayeredRaw {
                l1: toml::from_str(&fs::read_to_string(settings()).unwrap()).unwrap(),
                l2: layer(".vibe/settings.toml"),
                l3: layer(".vibe/settings.local.toml"),
                ..Default::default()
            };
            let prefs = AgentSettings::resolve_checked(&raw).unwrap().values["git"]
                .clone()
                .try_into()
                .unwrap();
            let p =
                workspace::proposal(&env::current_dir().unwrap(), &prefs, Some("main")).unwrap();
            assert_eq!(p.form.draft, enabled);
            assert_eq!(p.form.body, if enabled { "Checklist" } else { "" });
            assert_eq!(p.on_success == Destination::Review, enabled);
            assert_eq!(
                p.recipe.unwrap().map(|r| r.prompt),
                enabled.then(|| "topic to main".into())
            );
            assert_eq!(p.update.is_some(), enabled);
            assert_eq!(
                p.sync,
                if enabled {
                    SyncAction::FastForwardOnly
                } else {
                    SyncAction::Skip
                }
            );
            assert_eq!(git(&["rev-parse", "main"]), before);
        }
    });
}

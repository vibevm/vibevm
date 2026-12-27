#![deny(unsafe_code)]
use std::{env, fs, path::Path, process::Command};
fn isolated(name: &str, run: impl FnOnce()) {
    if env::var("PREFS_EFFECT_CHILD").as_deref() == Ok(name) {
        run();
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let project = root.join("project");
    fs::create_dir(&project).unwrap();
    let out = Command::new(env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        .current_dir(project)
        .env("PREFS_EFFECT_CHILD", name)
        .env("HOME", root)
        .env("USERPROFILE", root)
        .env("XDG_CONFIG_HOME", root.join("config"))
        .env("VIBE_SETTINGS", root.join("settings"))
        .env("VIBE_NO_DEFAULT_REGISTRY", "1")
        .env_remove("VIBE_AGENT_SESSION")
        .env_remove("VIBE_AGENT_TOKEN")
        .env_remove("VIBE_BOT_ID")
        .env_remove("VIBE_GITHUB_CLI_TIMEOUT")
        .env_remove("VIBE_GITHUB_CLI_TIMEOUT_MS")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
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
    assert!(out.status.success(), "{key}={value}: {out:?}");
}

use serde_json::json;
use vibe_agents::{
    Tier1Agent::{Claude, Codex},
    accounts::placement::Placement,
    catalog::{launch::actions, preflight::Search},
    chat::{preferences::Chat, view_bridge},
    hooks::installer::plan_install,
    launch_seam::{LocalProcessExecutor, terminal::TerminalPlan},
    orchestration::Engine,
    runtime::{
        bridge::Bridge,
        lifecycle::{Assertion, Awake},
    },
    sessions::history::{self, Entry, Index},
    state_api::rpc::{Caller, Dispatcher, Phase, WorkApi},
    trust::Profile,
};
fn path() -> std::path::PathBuf {
    Path::new(&env::var_os("VIBE_SETTINGS").unwrap()).join("settings.toml")
}
#[test]
fn terminal_limits() {
    isolated("terminal_limits", || {
        for (n, ram) in [(128, 1u64), (256, 2)] {
            save("cli.terminal_max_processes", &n.to_string());
            save("cli.terminal_memory_limits", &format!("{ram}G"));
            let plan = TerminalPlan::read(&path(), "linux").unwrap();
            // SET-CLI-TERMINAL-MAX-PROCESSES
            assert!(plan.scope.contains(&format!("--property=TasksMax={n}")));
            // SET-CLI-TERMINAL-MEMORY-LIMITS
            assert!(
                plan.scope
                    .contains(&format!("--property=MemoryMax={}", ram * 1073741824))
            );
        }
    });
}
#[test]
fn history_deletion() {
    isolated("history_deletion", || {
        let mut db = Index::open(Path::new("history.sqlite"), true)
            .unwrap()
            .unwrap();
        db.put(Entry {
            id: "sample".into(),
            title: "Design".into(),
            started_ms: 1,
            ..Default::default()
        })
        .unwrap();
        for require in [true, false] {
            save("general.confirm_delete_chat", &require.to_string());
            // SET-GENERAL-CONFIRM-DELETE-CHAT
            assert_eq!(
                Chat::load()
                    .delete_history(&mut db, "sample", false)
                    .unwrap(),
                (!require).then_some(true)
            );
        }
    });
}
#[test]
fn placement() {
    isolated("placement", || {
        let installed = ["Debian".into(), "Ubuntu".into()];
        for distro in ["Debian", "Ubuntu"] {
            save(
                "windows_runtime_default",
                &format!("{{kind=\"wsl\",distro={distro:?}}}"),
            );
            // SET-AGENTS-WINDOWS-RUNTIME-DEFAULT
            assert_eq!(
                Placement::read(&path()).windows(false, &installed).unwrap(),
                Some(distro)
            );
        }
    });
}
#[cfg(unix)]
#[test]
fn session_sharing() {
    isolated("session_sharing", || {
        let cwd = env::current_dir().unwrap();
        let shared = cwd.join(".shared-sessions");
        let foreign = cwd.join("shared");
        fs::create_dir(&shared).unwrap();
        fs::create_dir(&foreign).unwrap();
        for b in [false, true] {
            let home = cwd.join(b.to_string());
            fs::create_dir(&home).unwrap();
            save("codex_share_history", &b.to_string());
            // SET-AGENTS-CODEX-SHARE-HISTORY
            assert_eq!(
                Placement::read(&path())
                    .codex_history(&home, &shared)
                    .unwrap()
                    .is_symlink(),
                b
            );
            if b {
                let probe = cwd.join("foreign-probe");
                fs::create_dir(&probe).unwrap();
                assert_eq!(
                    Placement::read(&path())
                        .codex_history(&probe, &foreign)
                        .unwrap_err()
                        .kind(),
                    std::io::ErrorKind::PermissionDenied
                );
            }
        }
    });
}
#[test]
fn hook_plans() {
    isolated("hook_plans", || {
        let root = env::current_dir().unwrap();
        let configured = || view_bridge::configured(&path(), &root, true, true).is_some();
        for b in [false, true] {
            save("hook_prompt_policy", if b { "all" } else { "never" });
            // SET-AGENTS-HOOK-PROMPT-POLICY
            assert_eq!(
                plan_install(&root, &root, &[Claude])
                    .targets()
                    .iter()
                    .any(|t| t.selected),
                b
            );
            save("status_hooks", &b.to_string());
            // SET-AGENTS-STATUS-HOOKS
            assert_eq!(configured(), b);
        }
        for b in [false, true] {
            save("claude_subagent_navigation", &b.to_string());
            // SET-AGENTS-CLAUDE-SUBAGENT-NAVIGATION
            assert_eq!(configured(), b);
        }
    });
}
#[test]
fn suggestions() {
    isolated("suggestions", || {
        let predict =
            || Chat::load().suggestion("claude", None, |agent| Some(format!("from {agent}")));
        for b in [false, true] {
            save("chat_prompt_suggestions_fallback", &b.to_string());
            // SET-CHAT-PROMPT-SUGGESTIONS-FALLBACK
            assert_eq!(predict().is_some(), b);
        }
        for agent in ["codex", "qwen"] {
            save(
                "chat_prompt_suggestions_agent",
                &format!("{{mode=\"agent\",agent={agent:?}}}"),
            );
            // SET-CHAT-PROMPT-SUGGESTION-PREDICTOR
            assert_eq!(predict().unwrap(), format!("from {agent}"));
        }
    });
}
#[test]
fn default_action() {
    isolated("default_action", || {
        for agent in [Claude, Codex] {
            save("default_agent", agent.slug());
            // SET-AGENTS-DEFAULT-AGENT
            assert_eq!(actions(Claude, &[Claude, Codex], vec![])[0].agent, agent);
        }
    });
}
#[test]
fn inventory() {
    isolated("inventory", || {
        let cwd = env::current_dir().unwrap();
        let scan = || {
            let mut search = Search::local();
            search.only = Some(Codex);
            search.dirs = vec![cwd.clone()];
            search.inventory(&LocalProcessExecutor, &cwd)
        };
        for disabled in [false, true] {
            save(
                "per_agent_availability",
                if disabled { r#"["codex"]"# } else { "[]" },
            );
            // SET-AGENTS-PER-AGENT-AVAILABILITY
            assert_eq!(scan().is_empty(), disabled);
        }
    });
}
#[cfg(unix)]
#[test]
fn executable() {
    isolated("executable", || {
        let cwd = env::current_dir().unwrap();
        for name in ["first", "second"] {
            let bin = cwd.join(format!("{name}{}", env::consts::EXE_SUFFIX));
            use std::os::unix::fs::PermissionsExt;
            fs::write(&bin, "#!/bin/sh\nprintf 1.2.3\n").unwrap();
            fs::set_permissions(&bin, fs::Permissions::from_mode(0o700)).unwrap();
            save(
                "command_override",
                &format!("{{codex={:?}}}", bin.to_str().unwrap()),
            );
            // SET-AGENTS-COMMAND-OVERRIDE
            assert_eq!(
                Search::local()
                    .check(&LocalProcessExecutor, &cwd, Codex)
                    .executable,
                Some(bin)
            );
        }
    });
}
#[test]
fn sleep_inhibitor() {
    isolated("sleep_inhibitor", || {
        struct Held;
        impl Assertion for Held {
            fn held(&mut self) -> bool {
                true
            }
        }
        let acquire = || {
            let settings = json!(history::agents_at(&path()).unwrap());
            let mut request = None;
            Awake::default()
                .reconcile(&Bridge::power_preferences(&settings), false, |display| {
                    request = Some(display);
                    Ok(Box::new(Held))
                })
                .unwrap();
            request
        };
        for mode in ["off", "on"] {
            save("keep_awake", mode);
            // SET-AGENTS-KEEP-COMPUTER-AWAKE
            assert_eq!(acquire().is_some(), mode == "on");
        }
        for b in [false, true] {
            save("keep_display_on", &b.to_string());
            // SET-AGENTS-KEEP-SCREEN-ON
            assert_eq!(acquire(), Some(b));
        }
    });
}
#[test]
fn workspace_dispatch() {
    isolated("workspace_dispatch", || {
        let cwd = env::current_dir().unwrap();
        let mut work = WorkApi::new(
            Engine::memory().unwrap(),
            Profile {
                home: cwd.parent().unwrap().into(),
                claude_dir: None,
                ledger: cwd.join("ledger"),
            },
        );
        let mut d = Dispatcher::default();
        work.register(&mut d).unwrap();
        d.gates.open(Phase::Orchestration);
        d.tokens.register("test", Caller::Owner).unwrap();
        work.bind("test", "owner", true);
        let call = |method: &str| {
            let req=serde_json::from_value(json!({"method":method,"id":"plan","authToken":"test","params":{"cwd":cwd,"workspace":cwd}})).unwrap();
            work.dispatch(&d, &req, &false.into(), |_, _| {})
        };
        for mode in ["off", "in-process"] {
            save("agent_teams_mode", mode);
            // SET-AGENTS-CLAUDE-AGENT-TEAMS-MODE
            let result = call("teams.provision");
            if mode == "off" {
                assert_eq!(result, Err("teams_disabled"));
            } else {
                assert_eq!(result.unwrap()["mode"], mode);
            }
        }
        for mode in ["ask", "do-not-touch"] {
            save("workspace_trust", mode);
            // SET-AGENTS-WORKSPACE-TRUST
            let result = call("trust.plan");
            if mode == "ask" {
                result.unwrap();
            } else {
                assert_eq!(result, Err("workspace_untrusted"));
            }
        }
    });
}
#[test]
fn language() {
    isolated("language", || {
        for (lang, layer, marker) in [
            ("ja", "L1", None),
            ("en", "L1", Some("Usage:")),
            ("ru", "L1", Some("Использование:")),
            // Top-level help reads only L1; prefs get resolves the workspace.
            ("en", "L3", None),
        ] {
            let vibe = || Command::new(env!("CARGO_BIN_EXE_vibe"));
            let out = vibe()
                .args(["prefs", "set", "vibe.ui.language", lang, "--layer", layer])
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
            if layer == "L1" && lang == "en" {
                let file = std::path::PathBuf::from(env::var_os("VIBE_SETTINGS").unwrap())
                    .join("settings.toml");
                let raw: toml::Table = toml::from_str(&fs::read_to_string(file).unwrap()).unwrap();
                assert_eq!(raw["vibe"]["ui"]["language"].as_str(), Some("en"));
            }
            let resolved = vibe()
                .args(["--json", "prefs", "get", "vibe.ui.language"])
                .output()
                .unwrap();
            assert!(resolved.status.success(), "{resolved:?}");
            let data: serde_json::Value = serde_json::from_slice(&resolved.stdout).unwrap();
            assert_eq!(data["value"], lang, "{data}");
            if layer == "L3" {
                assert_eq!(data["layers"]["l1"], "ru");
                assert_eq!(data["layers"]["l3"], "en");
            }
            let Some(marker) = marker else { continue };
            let help = vibe().arg("--help").output().unwrap();
            assert!(help.status.success());
            // SET-APPEARANCE-LANGUAGE
            assert!(
                String::from_utf8_lossy(&help.stdout).contains(marker),
                "{help:?}"
            );
        }
    });
}

#![deny(unsafe_code)]
//! Exercise host readers in a fresh process so parallel tests never mutate shared environment.
use serde_json::{Value, json};
use std::{env, fs, path::Path, process::Command};
use vibe_agents::{
    Tier1Agent::{self, Claude, Codex},
    accounts::{
        claude_home::Reset,
        rotation::{Account, Cut, Registry},
        settings::reset_decision,
    },
    automations::{Caller, preferences::Defaults},
    catalog::{
        launch::{LaunchPlan, Request, plan},
        preflight::{Check, Verdict},
    },
    chat::preferences::{Chat, Turn},
    orchestration::skills,
    remote::{
        Caller::Person,
        ssh::{Client, Mode, Platform, Target},
    },
    sessions::history::{self, Entry, Index},
};
use vibe_settings::{agents::AgentSettings, loader::LayeredRaw};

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
        .env_remove("VIBE_SSH_BINARY")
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

fn resolved() -> toml::Table {
    let layer = |path| match fs::read_to_string(path) {
        Ok(text) => toml::from_str(&text).unwrap(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Default::default(),
        Err(e) => panic!("{e}"),
    };
    let raw = LayeredRaw {
        l1: layer(Path::new(&env::var_os("VIBE_SETTINGS").unwrap()).join("settings.toml")),
        l3: layer(".vibe/settings.local.toml".into()),
        ..Default::default()
    };
    AgentSettings::resolve(&raw).unwrap().values
}

fn launch(agent: Tier1Agent) -> LaunchPlan {
    let check = Check {
        agent,
        status: Verdict::Ready,
        executable: Some(agent.slug().into()),
        version: None,
        minimum_version: None,
        model_flag: true,
    };
    plan(
        &check,
        env::current_dir().unwrap(),
        &Request::default(),
        None,
    )
    .unwrap()
}

#[test]
fn launch_arguments() {
    isolated("launch_arguments", || {
        // witness: SET-AGENTS-PERMISSION-DEFAULT
        // witness: SET-AGENTS-PERMISSION-OVERRIDE
        for key in ["permission_default", "permission_overrides"] {
            for (mode, flag) in [("auto", "auto"), ("ask", "default")] {
                let value = if key == "permission_default" {
                    mode.into()
                } else {
                    format!(r#"{{claude="{mode}"}}"#)
                };
                save(key, &value);
                assert!(
                    launch(Claude)
                        .spec
                        .args
                        .windows(2)
                        .any(|w| w == ["--permission-mode", flag])
                );
            }
        }
        for value in ["alpha", "beta"] {
            // witness: SET-AGENTS-LAUNCH-CHOICES
            save(
                "launch_choices",
                &format!(r#"{{claude={{model="{value}"}}}}"#),
            );
            assert!(
                launch(Claude)
                    .spec
                    .args
                    .windows(2)
                    .any(|w| w == ["--model", value])
            );
            // witness: SET-AGENTS-DEFAULT-ARGS
            save("default_args", &format!(r#"{{claude="--label {value}"}}"#));
            assert!(
                launch(Claude)
                    .spec
                    .args
                    .windows(2)
                    .any(|w| w == ["--label", value])
            );
            // witness: SET-AGENTS-DEFAULT-ENV
            save(
                "default_env",
                &format!(r#"{{claude={{PROJECT_LABEL="{value}"}}}}"#),
            );
            assert_eq!(launch(Claude).spec.env["PROJECT_LABEL"], value);
        }
    });
}

#[test]
fn launch_notices() {
    isolated("launch_notices", || {
        // witness: SET-AGENTS-CLI-UPDATE-MODE
        for mode in ["off", "remind"] {
            save("cli_update_mode", mode);
            assert_eq!(
                launch(Codex)
                    .notices
                    .contains(&"Check for CLI updates between sessions"),
                mode == "remind"
            );
        }
        // witness: SET-AGENTS-CODEX-TERMINAL-SERVER-ISOLATION
        for isolated in [true, false] {
            save("codex_terminal_server_isolation", &isolated.to_string());
            assert_eq!(
                launch(Codex)
                    .spec
                    .env
                    .contains_key("CODEX_APP_SERVER_SOCKET"),
                isolated
            );
        }
        // witness: SET-AGENTS-CODEX-SHARED-SERVER-WARNING
        for warn in [false, true] {
            save("codex_shared_server_warning", &warn.to_string());
            assert_eq!(
                launch(Codex)
                    .notices
                    .iter()
                    .any(|s| s.starts_with("Shared Codex server")),
                warn
            );
        }
    });
}

fn accounts() -> Value {
    serde_json::to_value(resolved()).unwrap()["accounts"].clone()
}

fn registry(provider: &str) -> Registry {
    let entries = ["a", "b", "c"].map(|id| Account {
        id: id.into(),
        label: id.into(),
        runtime: "local".into(),
        paused: false,
        subscription: true,
        authenticated_ms: 1,
        signed_out_ms: None,
        cooldown_ms: 0,
        windows: vec![],
    });
    let mut r = Registry::new(provider, entries.into(), "a").unwrap();
    r.configure(&accounts(), 2);
    r
}

fn rotate(provider: &str, source: &str) -> Option<String> {
    let mut r = registry(provider);
    let cut = Cut {
        source: source.into(),
        observed_ms: 3,
        reset_ms: 100,
        verified_subscription: true,
    };
    let next = r.plan(&cut, 4)?;
    Some(r.commit(next, 5).unwrap().to)
}

#[test]
fn account_rotation() {
    isolated("account_rotation", || {
        // witness: SET-ACCOUNTS-AUTOMATIC-SWITCHING
        for enabled in [false, true] {
            save("accounts.automatic_switching", &enabled.to_string());
            assert_eq!(rotate("codex", "a").is_some(), enabled);
        }
        // witness: SET-ACCOUNTS-PROVIDER-ORDER
        for first in ["b", "c"] {
            save(
                "accounts.provider_order",
                &format!(r#"{{codex=["{first}"]}}"#),
            );
            assert_eq!(rotate("codex", "a").as_deref(), Some(first));
        }
        // witness: SET-ACCOUNTS-PAUSED-ACCOUNTS
        for (paused, dest) in [("c", "b"), ("b", "c")] {
            save(
                "accounts.paused_accounts",
                &format!(r#"{{codex=["{paused}"]}}"#),
            );
            assert_eq!(rotate("codex", "a").as_deref(), Some(dest));
        }
        // witness: SET-ACCOUNTS-MANAGED-DISPLAY-NAMES
        for label in ["Work", "Personal"] {
            save(
                "accounts.managed_display_names",
                &format!(r#"{{c="{label}"}}"#),
            );
            assert_eq!(rotate("codex", "a").as_deref(), Some(label));
        }
    });
}

#[test]
fn account_selection_and_reset() {
    isolated("account_selection_and_reset", || {
        save("accounts.automatic_switching", "true");
        // witness: SET-ACCOUNTS-ACTIVE-CLAUDE
        // witness: SET-ACCOUNTS-ACTIVE-CODEX
        for provider in ["claude", "codex"] {
            for id in ["b", "a"] {
                save(&format!("accounts.active_{provider}"), id);
                assert_eq!(rotate(provider, "a").is_some(), id == "a");
            }
            // witness: SET-ACCOUNTS-SKIP-CLAUDE-RESET-CONFIRM
            // witness: SET-ACCOUNTS-SKIP-CODEX-RESET-CONFIRM
            for skip in [true, false] {
                save(
                    &format!("accounts.skip_{provider}_reset_confirm"),
                    &skip.to_string(),
                );
                let decision = reset_decision(&accounts(), &json!({"provider":provider}), 1, false);
                assert!(matches!(
                    (skip, decision),
                    (true, Reset::Spend) | (false, Reset::Confirm(_))
                ));
            }
        }
    });
}

#[test]
fn ssh_launch() {
    isolated("ssh_launch", || {
        let target = Target {
            destination: "build".into(),
            unclaimed_hostname: None,
            port: None,
            identity_file: None,
            jump: None,
        };
        let client = Client {
            platform: Platform::Linux,
            reuse: None,
            state: env::current_dir().unwrap(),
            targets: [("build".into(), target)].into(),
        };
        let spec = || {
            client
                .plan("build", Person, Mode::Managed, "token".into())
                .unwrap()
        };
        // witness: SET-SSH-CONNECTION-REUSE
        for reuse in [false, true] {
            save("hosts.ssh_connection_reuse", &reuse.to_string());
            assert_eq!(spec().args.contains(&"ControlMaster=auto".into()), reuse);
        }
        for value in ["one", "two"] {
            // witness: SET-SSH-NATIVE-CLIENT-BINARY
            save("ssh.native_client_binary", value);
            assert_eq!(spec().program, value);
            // witness: SET-SSH-TARGET-CONNECTION-IDENTITY
            save(
                "ssh.target_connection_identity",
                &format!(r#"{{username="{value}",host="build"}}"#),
            );
            assert_eq!(spec().args.last().unwrap(), &format!("{value}@build"));
            // witness: SET-SSH-TARGET-JUMP-HOST
            // witness: SET-SSH-TARGET-IDENTITY-FILE
            for (key, flag) in [("target_jump_host", "-J"), ("target_identity_file", "-i")] {
                save(&format!("ssh.{key}"), value);
                assert!(spec().args.windows(2).any(|w| w == [flag, value]));
            }
        }
    });
}

#[test]
fn pairing_offers() {
    isolated("pairing_offers", || {
        use vibe_agents::{daemon::admission::Limit, runtime::bridge::Bridge};
        let state = tempfile::tempdir().unwrap();
        let mut bridge =
            Bridge::new_with_state(state.path(), "owner", Limit::resolve(None).unwrap()).unwrap();
        let rpc = |bridge: &mut Bridge, method: &str, params: Value| {
            bridge.dispatch(
                serde_json::from_value(json!({
                    "id":"pair", "authToken":"owner", "method":method, "params":params
                }))
                .unwrap(),
            )
        };
        let issue = |bridge: &mut Bridge| {
            let reply = rpc(bridge, "remote.pair.create", json!({"tty":true}));
            assert_eq!(reply["ok"], true);
            reply["result"]["code"].as_str().unwrap().to_owned()
        };
        let verify = |bridge: &mut Bridge, code: String| {
            rpc(
                bridge,
                "remote.pair.verify",
                json!({"code":code,"device":vec![2u8;32]}),
            )
        };
        for (key, before, after) in [
            // witness: SET-MOBILE-PAIRING-HOST-ADDRESS
            ("mobile.pairing_host_address", "192.0.2.1", "192.0.2.2"),
            // witness: SET-MOBILE-PAIRING-ROUTE-POLICY
            ("mobile.pairing_route_policy", "automatic", "local-only"),
            // witness: SET-MOBILE-PAIRING-ADVERTISE-LAN-WITH-RELAY
            ("mobile.pairing_advertise_lan_with_relay", "true", "false"),
            // witness: SET-REMOTE-PAIRING-INTERFACE
            (
                "remote.pairing_interface",
                r#"{adapter="eth0",ip="192.0.2.1"}"#,
                r#"{adapter="eth1",ip="192.0.2.2"}"#,
            ),
            // witness: SET-REMOTE-SERVE-PORT-AND-BIND
            (
                "remote.serve_port_and_bind",
                r#"{port=8001,bind="127.0.0.1"}"#,
                r#"{port=8002,bind="127.0.0.1"}"#,
            ),
        ] {
            save(key, before);
            // The bridge binds each pending code to the reach at issue time.
            let stable = issue(&mut bridge);
            save(key, before);
            assert_eq!(
                verify(&mut bridge, stable)["result"]["verified"],
                true,
                "{key}"
            );
            let pending = issue(&mut bridge);
            save(key, after);
            assert_eq!(
                verify(&mut bridge, pending)["error"]["code"],
                "pair_denied",
                "{key}"
            );
            let fresh = issue(&mut bridge);
            assert_eq!(
                verify(&mut bridge, fresh)["result"]["verified"],
                true,
                "{key}"
            );
        }
        // witness: SET-REMOTE-SERVE-PAIRING-AND-PUBLIC-POLICY
        for allowed in [true, false] {
            save(
                "remote.serve_pairing_and_public_policy",
                &format!("{{pairing={allowed},public=false}}"),
            );
            let reply = rpc(&mut bridge, "remote.pair.create", json!({"tty":true}));
            assert_eq!(reply["ok"], allowed);
            if !allowed {
                assert_eq!(reply["error"]["code"], "pair_denied");
            }
        }
    });
}

#[test]
fn history_search() {
    isolated("history_search", || {
        let path = Path::new("history.sqlite");
        // witness: SET-SESSION-HISTORY-SEARCH-ENABLED
        for enabled in [false, true] {
            save("session_history.search_enabled", &enabled.to_string());
            let db = Index::open(path, history::search_enabled()).unwrap();
            assert_eq!(db.is_some(), enabled);
            assert_eq!(path.exists(), enabled);
        }
        let mut db = Index::open(path, history::search_enabled())
            .unwrap()
            .unwrap();
        db.put(Entry {
            id: "a".into(),
            title: "walnut".into(),
            started_ms: 1,
            ..Default::default()
        })
        .unwrap();
        // witness: SET-SESSION-HISTORY-RETENTION-DAYS
        for days in [1, 3] {
            save("session_history.retention_days", &days.to_string());
            assert_eq!(
                db.search("walnut", 2 * 86_400_000).unwrap().len(),
                usize::from(days == 3)
            );
        }
    });
}

#[test]
fn skills_on_launch() {
    isolated("skills_on_launch", || {
        let path = Path::new(&env::var_os("VIBE_SETTINGS").unwrap()).join("settings.toml");
        for (key, name) in [
            // witness: SET-CLI-AGENT-SKILL-INSTALL
            ("cli.agent_skill_install", "vibe-cli"),
            // witness: SET-ORCHESTRATION-SKILL-INSTALL
            ("orchestration.skill_install", "vibe-orchestration"),
        ] {
            for enabled in [true, false] {
                save(key, &enabled.to_string());
                let state = tempfile::tempdir().unwrap();
                let mut args = vec![];
                skills::attach(&path, state.path(), &mut args).unwrap();
                let plugin = state.path().join(name);
                assert_eq!(args.iter().any(|a| Path::new(a) == plugin), enabled);
                assert_eq!(
                    plugin.join("skills").join(name).join("SKILL.md").exists(),
                    enabled
                );
            }
        }
    });
}

#[test]
fn transcript_layout() {
    isolated("transcript_layout", || {
        // witness: SET-CHAT-WIDTH
        for (width, columns) in [("comfortable", 80), ("wide", 120)] {
            save("chat.width", width);
            assert_eq!(
                Chat::for_workspace(&env::current_dir().unwrap()).columns(160),
                columns
            );
        }
        // witness: SET-CHAT-TURN-DIFF-SUMMARY
        for show in [false, true] {
            save("chat.turn_diff_summary", &show.to_string());
            let turn = Turn {
                text: "body",
                unread: false,
                pr: None,
                diff: Some("changed"),
                visual: None,
                ci: "",
            };
            let lines = Chat::for_workspace(&env::current_dir().unwrap()).transcript(turn, 80);
            assert_eq!(lines.iter().any(|s| s.contains("changed")), show);
        }
    });
}

#[test]
fn delete_confirmation() {
    isolated("delete_confirmation", || {
        // witness: SET-AUTOMATIONS-SKIP-DELETE-CONFIRM
        let rule = Path::new("draft.md");
        fs::File::create(rule).unwrap();
        for skip in [false, true] {
            save("automations.skip_delete_confirm", &skip.to_string());
            assert_eq!(
                Defaults::load()
                    .delete(Caller::Owner, rule, "", false)
                    .unwrap(),
                skip
            );
            assert_eq!(rule.exists(), !skip);
        }
    });
}

// Exercise the sidebar preview, not execution of a destructive cleanup.
#[test]
fn cleanup_preview() {
    use vibe_wt::lifetime::cleanup::{Candidate, Hold, Member, Policy, evaluate_cleanup_plan};
    isolated("cleanup_preview", || {
        let eligible = |merged, unchanged, local_files| {
            let prefs = resolved();
            let policy =
                Policy::from_settings(prefs["cleanup"].as_table().unwrap(), Default::default())
                    .unwrap();
            let mut member = Member {
                repo: "sample".into(),
                git_verified: true,
                merged,
                unchanged,
                holds: Default::default(),
            };
            if local_files {
                member.holds.insert(Hold::LocalFiles);
            }
            let candidate = Candidate {
                id: "local:sample".into(),
                enclosing: None,
                siblings: vec![],
                members: vec![member],
                created_ms: 1,
                active_ms: 1,
                automation: false,
                worker: false,
                bot: false,
            };
            evaluate_cleanup_plan(&[candidate], &policy, 3 * 86_400_000, false)[0]
                .decision
                .is_ok()
        };
        // witness: SET-CLEANUP-MERGED
        for enabled in [false, true] {
            save("cleanup.merged", &enabled.to_string());
            assert_eq!(eligible(true, false, false), enabled);
        }
        // witness: SET-CLEANUP-KEEP-IGNORED-FILES
        for mode in ["any-local-files", "uncommitted"] {
            save("cleanup.keep_ignored_files", mode);
            assert_eq!(eligible(true, false, true), mode == "uncommitted");
        }
        // witness: SET-CLEANUP-UNCHANGED
        // witness: SET-CLEANUP-INACTIVE
        for key in ["unchanged", "inactive"] {
            for days in [5, 1] {
                save(
                    &format!("cleanup.{key}"),
                    &format!("{{enabled=true,after_days={days}}}"),
                );
                assert_eq!(
                    eligible(false, key == "unchanged", false),
                    days == 1,
                    "{key}"
                );
            }
        }
    });
}

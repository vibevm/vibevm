#![deny(unsafe_code)]
use std::{env, process::Command};
use vibe_agents::{
    automations::{Caller, Rule, preferences::Defaults},
    bots::preferences::Bots,
};

fn isolated(name: &str, run: impl FnOnce()) {
    if env::var("PREFS_K_CHILD").as_deref() == Ok(name) {
        run();
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let out = Command::new(env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        .current_dir(root)
        .env("PREFS_K_CHILD", name)
        .env("HOME", root)
        .env("USERPROFILE", root)
        .env("VIBE_SETTINGS", root.join("settings"))
        .env("VIBE_AGENTS_STATE_DIR", root.join("state"))
        .env_remove("VIBE_AGENT_SESSION")
        .env_remove("VIBE_AGENT_TOKEN")
        .env_remove("VIBE_SESSION_TOOL_TOKEN")
        .env_remove("VIBE_LAUNCH_TOKEN")
        .env_remove("VIBE_SESSION_TOOL_FILE")
        .env_remove("VIBE_BOT_ID")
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

#[test]
fn rule_events() {
    isolated("rule_events", || {
        // SET-AUTOMATIONS-EVENT-TRIGGERS
        for (field, event) in [
            ("event", "git.push"),
            ("trigger", "ci.failed"),
            ("name", "agent.finished"),
        ] {
            save(
                "automations.event_triggers",
                &format!(r#"[{{ {field} = "{event}" }}]"#),
            );
            let draft = Defaults::load()
                .draft(Caller::Owner, "test", "review changes")
                .unwrap();
            assert_eq!(Rule::parse(&draft).unwrap().meta().on, [event]);
        }
    });
}
#[test]
fn bot_admission() {
    isolated("bot_admission", || {
        // SET-BOTS-ENABLED
        for enabled in [false, true] {
            save("bots.enabled", &enabled.to_string());
            assert_eq!(
                Bots::load().import_skills(&[], |_| {}),
                if enabled {
                    Ok(())
                } else {
                    Err("bots disabled")
                }
            );
        }
    });
}
#[test]
fn default_host() {
    isolated("default_host", || {
        // SET-WORKSPACES-DEFAULT-HOST
        for host in ["builder-a", "builder-b"] {
            save("hosts.default_host", host);
            let out = Command::new(env!("CARGO_BIN_EXE_vibe"))
                .args(["agents", "agent", "list", "--json"])
                .output()
                .unwrap();
            let row: serde_json::Value =
                serde_json::from_slice(&out.stderr).unwrap_or_else(|_| panic!("{out:?}"));
            assert_eq!(row["host"], host, "{row}");
            assert!(
                row.to_string().contains(&format!("resume --host={host}")),
                "{row}"
            );
        }
    });
}

#[test]
fn proxy_environment() {
    isolated("proxy_environment", || {
        let launch = || {
            let mut env = std::collections::BTreeMap::new();
            vibe_agents::runtime::bridge::proxy::apply(&env::current_dir().unwrap(), &mut env);
            env
        };
        // SET-ADVANCED-HTTP-PROXY-URL
        for url in [
            "http://proxy.test:8080",
            "https://other.test:9443",
            "socks://proxy.test",
            "socks4://proxy.test",
            "socks5://proxy.test:1080",
        ] {
            save("advanced.http_proxy_url", url);
            let env = launch();
            for key in ["HTTP_PROXY", "HTTPS_PROXY", "http_proxy", "https_proxy"] {
                assert_eq!(env[key], url);
            }
        }
        // SET-ADVANCED-HTTP-PROXY-BYPASS-RULES
        for (input, expected) in [
            ("localhost\ninternal.test", "localhost,internal.test"),
            ("localhost; internal.test", "localhost,internal.test"),
            ("127.0.0.1,*.test", "127.0.0.1,*.test"),
        ] {
            save("advanced.http_proxy_bypass_rules", input);
            let env = launch();
            assert_eq!(env["NO_PROXY"], expected);
            assert_eq!(env["no_proxy"], expected);
        }
    });
}

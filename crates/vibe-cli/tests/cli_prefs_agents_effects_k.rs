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

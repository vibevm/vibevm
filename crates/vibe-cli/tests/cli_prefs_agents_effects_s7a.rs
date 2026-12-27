#![deny(unsafe_code)]
use serde_json::{Value, json};
use std::{env, fs, process::Command};
use vibe_agents::{daemon::admission::Limit, runtime::bridge::Bridge};

fn save(key: &str, value: &str) {
    let out = Command::new(env!("CARGO_BIN_EXE_vibe"))
        .args(["prefs", "set", &format!("agents.{key}"), value])
        .output()
        .unwrap();
    assert!(out.status.success(), "{key}={value}: {out:?}");
}
fn dispatch(b: &mut Bridge, token: &str, method: &str, params: Value) -> Value {
    b.dispatch(
        serde_json::from_value(
            json!({"id":"test","authToken":token,"method":method,"params":params}),
        )
        .unwrap(),
    )
}
fn call(b: &mut Bridge, method: &str, params: Value) -> Value {
    let response = dispatch(b, "owner", method, params);
    assert_eq!(response["ok"], true, "{method}: {response}");
    response["result"].clone()
}
fn policy(b: &mut Bridge) -> Value {
    call(
        b,
        "bots.list",
        json!({"operation":"policy","name":"alpha","projects":["one","two"],"servers":["docs"],"action":"edit","profile_allows":true}),
    )
}
fn templates(b: &mut Bridge) -> String {
    policy(b)["templates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t.as_str().unwrap())
        .collect::<Vec<_>>()
        .join("\n")
}
#[test]
fn saved_bot_preferences_reach_owner_bridge() {
    if env::var_os("S7A_BOT_CHILD").is_none() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        fs::create_dir(root.join("state")).unwrap();
        // Supply deterministic, version-reporting binaries for catalog preflight.
        for name in ["codex", "qwen"] {
            let dest = root.join(format!("{name}{}", env::consts::EXE_SUFFIX));
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::write(&dest, "#!/bin/sh\necho 1.0.0\n").unwrap();
                fs::set_permissions(&dest, fs::Permissions::from_mode(0o700)).unwrap();
            }
            #[cfg(not(unix))]
            fs::copy(env!("CARGO_BIN_EXE_vibe"), &dest).unwrap();
        }
        let out = Command::new(env::current_exe().unwrap())
            .args([
                "--exact",
                "saved_bot_preferences_reach_owner_bridge",
                "--nocapture",
            ])
            .current_dir(root)
            .env("S7A_BOT_CHILD", "1")
            .env("TZ", "America/New_York")
            .env("PATH", root)
            .env("HOME", root)
            .env("USERPROFILE", root)
            .env("XDG_CONFIG_HOME", root.join("config"))
            .env("VIBE_SETTINGS", root.join("settings"))
            .env("VIBE_AGENTS_STATE_DIR", root.join("state"))
            .env("VIBE_NO_DEFAULT_REGISTRY", "1")
            .env_remove("VIBE_AGENT_SESSION")
            .env_remove("VIBE_AGENT_TOKEN")
            .env_remove("VIBE_BOT_ID")
            .env_remove("VIBE_LAUNCH_TOKEN")
            .env_remove("VIBE_SESSION_TOOL_TOKEN")
            .env_remove("VIBE_SESSION_TOOL_FILE")
            .output()
            .unwrap();
        assert!(
            out.status.success() && String::from_utf8_lossy(&out.stdout).contains("1 passed"),
            "{out:?}"
        );
        return;
    }
    let state = env::current_dir().unwrap().join("state");
    let mut b = Bridge::new_with_state(&state, "owner", Limit::resolve(None).unwrap()).unwrap();
    // SET-BOTS-BOT-NAME, SET-BOTS-BOT-AGENT-AND-LAUNCH
    for (name, agent) in [("alpha", "codex"), ("beta", "qwen")] {
        save("bots.bot_name", name);
        save("bots.bot_agent_and_launch", &format!("{{agent='{agent}'}}"));
        let create = json!({"operation":"from_preferences","seed":"review"});
        assert_eq!(
            dispatch(&mut b, "invalid", "bots.create", create.clone())["ok"],
            false
        );
        assert_eq!(call(&mut b, "bots.create", create)["name"], name);
        let row = call(
            &mut b,
            "bots.list",
            json!({"operation":"policy","name":name,"action":"read"}),
        );
        assert_eq!(row["agent"], agent);
        assert_eq!(row["would_allow"], false);
    }
    assert_eq!(policy(&mut b)["templates"], json!([]));
    let project = env::current_dir().unwrap().join("project");
    let dir = project.join(".vibe");
    fs::create_dir_all(&dir).unwrap();
    let params = json!({"workspace":project,"operation":"policy","name":"alpha","action":"edit","profile_allows":true});
    let settings = "[agents.bots]\nbot_permissions=\"ask\"\nbot_proactive_scan_enabled=true\nbot_proactive_scan_focus=\"local topic\"\nbot_memory_upkeep_enabled=true\n";
    fs::write(dir.join("settings.toml"), settings).unwrap();
    let tracked = call(&mut b, "bots.list", params.clone());
    assert_eq!(tracked["templates"], json!([]));
    assert_ne!(tracked["mode"], "ask");
    fs::write(dir.join("settings.local.toml"), settings).unwrap();
    let local = call(&mut b, "bots.list", params);
    assert_eq!(local["mode"], "ask");
    let rules = local["templates"].as_array().unwrap();
    assert_eq!(rules.len(), 2);
    assert!(
        rules
            .iter()
            .all(|v| v.as_str().unwrap().contains("America/New_York"))
    );
    assert!(rules[0].as_str().unwrap().contains("local topic"));
    assert_eq!(policy(&mut b)["templates"], json!([]));
    // SET-BOTS-ENABLED
    let submit = json!({"operation":"submit","name":"alpha","message":"hello"});
    save("bots.enabled", "false");
    assert_eq!(
        dispatch(&mut b, "owner", "bots.send_mail", submit.clone())["error"]["code"],
        "bots disabled"
    );
    save("bots.enabled", "true");
    assert_eq!(call(&mut b, "bots.send_mail", submit)["messages"], 1);
    // SET-BOTS-BOT-PERMISSIONS
    for (mode, allowed) in [("ask", false), ("accept-edits", true)] {
        save("bots.bot_permissions", mode);
        let row = policy(&mut b);
        assert_eq!(row["mode"], mode);
        assert_eq!(row["would_allow"], allowed);
    }
    // SET-BOTS-BOT-SKILL-PROJECTS
    for id in ["one", "two"] {
        save(
            "bots.bot_skill_projects",
            &format!("['{id}','not-offered']"),
        );
        assert_eq!(policy(&mut b)["projects"], json!([id]));
    }
    // SET-MCP-PER-AGENT-ENABLEMENT, SET-NOTIFICATIONS-AGENT-TASK-COMPLETE
    for (disabled, expected) in [("['codex']", json!([])), ("['qwen']", json!(["docs"]))] {
        save("mcp.per_agent_enablement", disabled);
        assert_eq!(policy(&mut b)["servers"], expected);
    }
    for enabled in [false, true] {
        save("attention.notify.review", &enabled.to_string());
        let reply = call(
            &mut b,
            "bots.send_mail",
            json!({"operation":"reply","name":"alpha","message":"done"}),
        );
        assert_eq!(reply["notify"], enabled);
    }
    // SET-BOTS-BOT-PROACTIVE-SCAN-ENABLED, SET-BOTS-BOT-MEMORY-UPKEEP-ENABLED
    for (key, needle) in [
        ("bots.bot_proactive_scan_enabled", "alpha-scan"),
        ("bots.bot_memory_upkeep_enabled", "alpha-upkeep"),
    ] {
        for enabled in [false, true] {
            save(key, &enabled.to_string());
            assert_eq!(templates(&mut b).contains(needle), enabled);
        }
    }
    // SET-BOTS-BOT-PROACTIVE-SCAN-CADENCE
    for (cadence, clock) in [
        ("mornings", "0 8 * * MON-FRI"),
        ("twice daily", "0 8,13 * * MON-FRI"),
    ] {
        save("bots.bot_proactive_scan_cadence", cadence);
        assert!(templates(&mut b).contains(clock));
    }
    // SET-BOTS-BOT-PROACTIVE-SCAN-WEEKDAYS
    for (value, days) in [("false", "*"), ("true", "MON-FRI")] {
        save("bots.bot_proactive_scan_weekdays", value);
        assert!(templates(&mut b).contains(&format!("0 8,13 * * {days}")));
    }
    // SET-BOTS-BOT-PROACTIVE-SCAN-FOCUS
    for focus in ["dependencies", "documentation"] {
        save("bots.bot_proactive_scan_focus", focus);
        assert!(templates(&mut b).contains(&format!("Read-only scan: {focus}")));
    }
    // SET-BOTS-BOT-MEMORY-UPKEEP-SCHEDULE
    for (spec, clock) in [
        ("{frequency='daily',time='04:30'}", "30 04 * * *"),
        ("{frequency='weekly',time='14:00'}", "00 14 * * MON"),
    ] {
        save("bots.bot_memory_upkeep_schedule", spec);
        assert!(templates(&mut b).contains(clock));
    }
}

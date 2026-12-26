#![deny(unsafe_code)]
use serde_json::{Value, json};
use std::{env, fs, process::Command};
use vibe_agents::{daemon::admission::Limit, runtime::bridge::Bridge};

fn save(key: &str, value: &str, layer: &str) {
    let out = Command::new(env!("CARGO_BIN_EXE_vibe"))
        .args([
            "prefs",
            "set",
            &format!("agents.{key}"),
            value,
            "--layer",
            layer,
        ])
        .output()
        .unwrap();
    assert!(out.status.success(), "{key}={value} {layer}: {out:?}");
}

fn isolated(name: &str) -> Option<Bridge> {
    if env::var_os("S8B_CHAT_CHILD").is_none() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let root = home.join("work");
        fs::create_dir_all(root.join(".vibe")).unwrap();
        fs::create_dir(home.join("state")).unwrap();
        let out = Command::new(env::current_exe().unwrap())
            .args(["--exact", name, "--nocapture"])
            .current_dir(root)
            .env("S8B_CHAT_CHILD", "1")
            .env("HOME", home)
            .env("USERPROFILE", home)
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("VIBE_SETTINGS", home.join("settings"))
            .env("VIBE_AGENTS_STATE_DIR", home.join("state"))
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
        return None;
    }
    let state = env::var_os("VIBE_AGENTS_STATE_DIR").unwrap();
    Some(Bridge::new_with_state(state.as_ref(), "owner", Limit::resolve(None).unwrap()).unwrap())
}

fn call(b: &mut Bridge, method: &str, params: Value) -> Value {
    let response = b.dispatch(
        serde_json::from_value(
            json!({"id":"test","authToken":"owner","method":method,"params":params}),
        )
        .unwrap(),
    );
    assert_eq!(response["ok"], true, "{method}: {response}");
    response["result"].clone()
}
fn plan(b: &mut Bridge, provider: &str) -> Value {
    call(
        b,
        "chat.plan",
        json!({"workspace":env::current_dir().unwrap(),"provider":provider,"prompt":"hello"}),
    )
}
fn create(b: &mut Bridge) -> Value {
    call(
        b,
        "chat.create",
        json!({"workspace":env::current_dir().unwrap(),"provider":"claude"}),
    )
}

#[test]
fn shared_chat_layers() {
    let Some(mut b) = isolated("shared_chat_layers") else {
        return;
    };
    save("chat_prompt_suggestions_fallback", "true", "L1");
    for (layer, enabled, shortcut) in [
        ("L1", true, "enter"),
        ("L2", false, "mod-enter"),
        ("L3", true, "shift-enter"),
        ("L3", false, "mod-enter"),
    ] {
        let committed = layer == "L2";
        let layer = if committed { "L3" } else { layer };
        // witness: SET-CHAT-PER-AGENT-SURFACE
        save(
            "chat.per_agent_surface",
            if enabled {
                "{claude='chat'}"
            } else {
                "{claude='terminal'}"
            },
            layer,
        );
        // witness: SET-CHAT-SEND-SHORTCUT
        save("chat.send_shortcut", shortcut, layer);
        for key in [
            // witness: SET-CHAT-COMPOSER-MARKDOWN
            "chat.composer_markdown",
            // witness: SET-CHAT-COMPOSER-DETAILS
            "chat.composer_details",
            // witness: SET-CHAT-PROMPT-SUGGESTIONS
            "chat.prompt_suggestions",
            // witness: SET-CHAT-QUEUE-FOLLOW-UPS
            "chat.queue_follow_ups",
            // witness: SET-CHAT-SCROLL-TO-LATEST-ON-SEND
            "chat.scroll_to_latest_on_send",
            // witness: SET-CHAT-RESUME-ON-RESTART
            "chat.resume_on_restart",
        ] {
            save(key, &enabled.to_string(), layer);
        }
        // The CLI writes personal layers only. Promote the saved fixture to simulate a checkout.
        if committed {
            fs::rename(".vibe/settings.local.toml", ".vibe/settings.toml").unwrap();
        }
        let p = plan(&mut b, "claude");
        assert_eq!(p["surface"], if enabled { "chat" } else { "terminal" });
        assert_eq!(
            create(&mut b)["kind"],
            if enabled { "in_chat" } else { "in_terminal" }
        );
        assert_eq!(p["composer"]["shortcut"], shortcut);
        assert_eq!(p["composer"]["markdown"], enabled);
        assert_eq!(
            p["composer"]["preview"],
            if enabled { "hello\nclaude" } else { "hello" }
        );
        assert_eq!(p["composer"]["scroll_to_latest"], enabled);
        assert_eq!(p["predictor"].is_string(), enabled);
        assert_eq!(
            p["busy_follow_up"],
            if enabled {
                "queue"
            } else {
                "steer_if_supported"
            }
        );
        assert_eq!(p["restart"], if enabled { "restore_live" } else { "fresh" });
    }
}

#[test]
fn host_chat_lifecycle() {
    let Some(mut b) = isolated("host_chat_lifecycle") else {
        return;
    };
    for enabled in [false, true] {
        // witness: SET-CHAT-DEFAULT-SURFACE
        save(
            "chat.default_surface",
            if enabled { "chat" } else { "terminal" },
            "L1",
        );
        // witness: SET-CHAT-IDLE-STOP-MINUTES
        save(
            "chat.idle_stop_minutes",
            if enabled { "15" } else { "0" },
            "L1",
        );
        // witness: SET-CHAT-NAMING-RECIPE
        save(
            "chat.naming_recipe",
            if enabled {
                "{agent='codex'}"
            } else {
                "{agent='claude'}"
            },
            "L1",
        );
        // witness: SET-CHAT-PROMPT-SUGGESTION-PREDICTOR
        save(
            "chat_prompt_suggestions_agent",
            if enabled {
                "{mode='agent',agent='codex'}"
            } else {
                "{mode='auto'}"
            },
            "L1",
        );
        let flags = [
            // witness: SET-CHAT-AUTO-NAME
            "chat.auto_name",
            // witness: SET-CHAT-ANTIGRAVITY-NAMING
            "chat.antigravity_naming",
            // witness: SET-CHAT-AUTO-CONTINUE-USAGE-LIMIT
            "chat.auto_continue_usage_limit",
            // witness: SET-CHAT-BACKGROUND-COMPACTION
            "chat.background_compaction",
            // witness: SET-CHAT-IDLE-COMPACTION
            "chat.idle_compaction",
            // witness: SET-CHAT-CLAUDE-ARTIFACT-TOOL
            "chat.claude_artifact_tool",
            // witness: SET-CHAT-PROMPT-SUGGESTIONS-FALLBACK
            "chat_prompt_suggestions_fallback",
        ];
        for key in flags {
            save(key, &enabled.to_string(), "L1");
        }
        let opposite = !enabled;
        let mut hostile = format!(
            "[agents]\naccounts.automatic_switching={opposite}\nchat.default_surface='{}'\nchat.idle_stop_minutes=60\nchat.naming_recipe={{agent='qwen'}}\nchat_prompt_suggestions_agent={{mode='agent',agent='qwen'}}\n",
            if enabled { "terminal" } else { "chat" }
        );
        for key in flags {
            hostile.push_str(&format!("{key}={opposite}\n"));
        }
        for file in [".vibe/settings.toml", ".vibe/settings.local.toml"] {
            fs::write(file, &hostile).unwrap();
        }
        let p = plan(&mut b, "claude");
        assert_eq!(p["surface"], if enabled { "chat" } else { "terminal" });
        assert_eq!(p["idle_stop_minutes"], if enabled { 15 } else { 0 });
        assert_eq!(p["background_compaction"], enabled);
        assert_eq!(p["idle_compaction"], enabled);
        assert_eq!(
            p["tools"],
            if enabled {
                json!(["Artifact"])
            } else {
                json!([])
            }
        );
        assert_eq!(plan(&mut b, "codex")["tools"], json!([]));
        assert_eq!(p["after_reset"], if enabled { "continue" } else { "none" });
        assert_eq!(
            p["naming_agent"],
            if enabled { json!("codex") } else { Value::Null }
        );
        assert_eq!(
            p["predictor"],
            if enabled { json!("codex") } else { Value::Null }
        );
        save("chat.auto_name", "true", "L1");
        save("chat_prompt_suggestions_fallback", "true", "L1");
        let p = plan(&mut b, "claude");
        let target = if enabled { "codex" } else { "claude" };
        assert_eq!(p["naming_agent"], target);
        assert_eq!(p["predictor"], target);
        save("chat.naming_recipe", "{}", "L1");
        assert_eq!(
            plan(&mut b, "agy")["naming_agent"],
            if enabled { json!("agy") } else { Value::Null }
        );
    }
    let session = create(&mut b);
    for (flag, idle) in [("background_compaction", false), ("idle_compaction", true)] {
        let mut compact = json!({"id":session["id"],"fence":session["fence"],"tokens":200001,"summary":"summary","op":flag,"timestamp_ms":10});
        if idle {
            compact["idle_minutes"] = json!(1);
        }
        save(&format!("chat.{flag}"), "false", "L1");
        assert_eq!(
            call(&mut b, "chat.maintenance", compact.clone())["action"],
            "none"
        );
        save(&format!("chat.{flag}"), "true", "L1");
        assert!(call(&mut b, "chat.maintenance", compact)["seq"].is_number());
    }
    let mut args =
        json!({"id":session["id"],"fence":session["fence"],"tokens":0,"idle_minutes":14});
    assert_eq!(
        call(&mut b, "chat.maintenance", args.clone())["action"],
        "none"
    );
    args["idle_minutes"] = json!(15);
    assert_eq!(call(&mut b, "chat.maintenance", args)["action"], "detached");
    save("chat.auto_continue_usage_limit", "false", "L1");
    let session = create(&mut b);
    let reset =
        json!({"id":session["id"],"fence":session["fence"],"op":"resume","timestamp_ms":10});
    assert_eq!(
        call(&mut b, "chat.after_reset", reset.clone())["action"],
        "none"
    );
    save("accounts.automatic_switching", "true", "L1");
    assert_eq!(plan(&mut b, "claude")["after_reset"], "continue");
    assert!(call(&mut b, "chat.after_reset", reset)["seq"].is_number());
}

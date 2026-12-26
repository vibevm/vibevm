#![deny(unsafe_code)]
use std::{fs, path::PathBuf, process::Command};
use vibe_agents::{
    AttentionState, PaneOwner, StatusEngine, Tier1Agent, WorkspaceRef,
    attention::{Context, Router},
    chat::{
        preferences::{Chat, Composer, Turn},
        view_bridge::{Pane, Registry},
    },
    sessions::{
        journal::Journal,
        session::{Kind, Session},
    },
};
use vibe_settings::{agents::AgentSettings, loader::LayeredRaw};

struct Prefs(tempfile::TempDir);
impl Prefs {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("project")).unwrap();
        Self(root)
    }
    fn host(&self) -> PathBuf {
        self.0.path().join("settings/settings.toml")
    }
    fn save(&self, key: &str, value: &str) {
        let root = self.0.path();
        let out = Command::new(env!("CARGO_BIN_EXE_vibe"))
            .args(["prefs", "set", &format!("agents.{key}"), value])
            .current_dir(root.join("project"))
            .env("HOME", root)
            .env("USERPROFILE", root)
            .env("XDG_CONFIG_HOME", root.join("config"))
            .env("VIBE_SETTINGS", root.join("settings"))
            .env("VIBE_NO_DEFAULT_REGISTRY", "1")
            .env_remove("VIBE_AGENT_SESSION")
            .env_remove("VIBE_AGENT_TOKEN")
            .env_remove("VIBE_BOT_ID")
            .output()
            .unwrap();
        assert!(out.status.success(), "{key}={value}: {out:?}");
    }
    fn resolved(&self) -> toml::Table {
        let layer = |p: PathBuf| match fs::read_to_string(p) {
            Ok(text) => toml::from_str(&text).unwrap(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Default::default(),
            Err(e) => panic!("{e}"),
        };
        AgentSettings::resolve(&LayeredRaw {
            l1: layer(self.host()),
            l3: layer(self.0.path().join("project/.vibe/settings.local.toml")),
            ..Default::default()
        })
        .unwrap()
        .values
    }
}

fn toggle(key: &str, effect: impl Fn(Chat) -> bool) {
    let prefs = Prefs::new();
    for enabled in [false, true] {
        prefs.save(&format!("chat.{key}"), &enabled.to_string());
        assert_eq!(effect(Chat::resolved(prefs.resolved())), enabled, "{key}");
    }
}

#[test]
fn titles_and_suggestions() {
    // SET-CHAT-ANTIGRAVITY-NAMING
    toggle("antigravity_naming", |c| {
        c.title("antigravity", "hello", |_, _| Some("title".into()))
            .is_some()
    });
    // SET-CHAT-AUTO-NAME
    toggle("auto_name", |c| {
        c.title("claude", "hello", |_, _| Some("title".into()))
            .is_some()
    });
    // SET-CHAT-PROMPT-SUGGESTIONS
    toggle("prompt_suggestions", |c| {
        c.suggestion("claude", Some("continue".into()), |_| unreachable!())
            .is_some()
    });
    let prefs = Prefs::new();
    for provider in ["claude", "codex"] {
        prefs.save("chat.naming_recipe", &format!("{{agent='{provider}'}}"));
        // SET-CHAT-NAMING-RECIPE
        assert_eq!(
            Chat::resolved(prefs.resolved())
                .title("pi", "hello", |who, _| Some(who.into()))
                .as_deref(),
            Some(provider)
        );
    }
}

#[test]
fn maintenance_and_tools() {
    // SET-CHAT-CLAUDE-ARTIFACT-TOOL
    toggle("claude_artifact_tool", |c| {
        let mut tools = vec![];
        c.register_tools("claude", |t| tools.push(t.to_owned()));
        tools == ["Artifact"]
    });
    // SET-CHAT-AUTO-CONTINUE-USAGE-LIMIT
    toggle("auto_continue_usage_limit", |c| {
        let mut resumed = false;
        c.after_reset(|| resumed = true);
        resumed
    });
    let compact = |c: Chat, idle| {
        let mut ran = false;
        c.maintenance("claude", idle, 210_000, || unreachable!(), || ran = true);
        ran
    };
    // SET-CHAT-IDLE-COMPACTION
    toggle("idle_compaction", |c| compact(c, Some(1)));
    // SET-CHAT-BACKGROUND-COMPACTION
    toggle("background_compaction", |c| compact(c, None));
    let prefs = Prefs::new();
    for (limit, expected) in [("5", true), ("15", false)] {
        prefs.save("chat.idle_stop_minutes", limit);
        let mut stopped = false;
        Chat::resolved(prefs.resolved()).maintenance(
            "claude",
            Some(10),
            0,
            || stopped = true,
            || unreachable!(),
        );
        // SET-CHAT-IDLE-STOP-MINUTES
        assert_eq!(stopped, expected);
    }
}

#[test]
fn rendered_content() {
    // SET-CHAT-COMPOSER-DETAILS
    toggle("composer_details", |c| {
        c.compose("draft", "info") == "draft\ninfo"
    });
    // SET-CHAT-COMPOSER-MARKDOWN
    toggle("composer_markdown", |c| {
        c.compose("<script>", "") == "&lt;script&gt;"
    });
    let includes = |c: Chat, line: &str| {
        c.transcript(
            Turn {
                text: "hello",
                unread: true,
                pr: Some("PR"),
                visual: Some("chart"),
                ci: "passed",
                ..Default::default()
            },
            80,
        )
        .iter()
        .any(|s| s == line)
    };
    // SET-CHAT-MARK-NEW-MESSAGES
    toggle("mark_new_messages", |c| includes(c, "── ● ──"));
    // SET-CHAT-OPENED-PULL-REQUESTS
    toggle("opened_pull_requests", |c| includes(c, "PR"));
    // SET-CHAT-INLINE-VISUALS
    toggle("inline_visuals", |c| includes(c, "chart"));
    // SET-CHAT-CI-RESULT-LINES
    toggle("ci_result_lines", |c| includes(c, "passed"));
}

#[test]
fn submission() {
    let draft = || Composer {
        draft: "next".into(),
        scroll_back: 5,
        ..Default::default()
    };
    // SET-CHAT-QUEUE-FOLLOW-UPS
    toggle("queue_follow_ups", |c| {
        let mut state = draft();
        c.submit(&mut state, "enter", true, true, |_, _| true);
        state.pending.front().is_some_and(|s| s == "next")
    });
    // SET-CHAT-SCROLL-TO-LATEST-ON-SEND
    toggle("scroll_to_latest_on_send", |c| {
        let mut state = draft();
        c.submit(&mut state, "enter", false, false, |_, _| true);
        state.scroll_back == 0
    });
    let prefs = Prefs::new();
    for (key, left) in [("enter", ""), ("mod-enter", "next\n")] {
        prefs.save("chat.send_shortcut", key);
        let mut state = draft();
        Chat::resolved(prefs.resolved()).submit(&mut state, "enter", false, false, |_, _| true);
        // SET-CHAT-SEND-SHORTCUT
        assert_eq!(state.draft, left);
    }
}

#[test]
fn session_creation() {
    let prefs = Prefs::new();
    let j = Journal::open(&prefs.0.path().join("journal.db")).unwrap();
    let create = || {
        let s = Session {
            provider: "claude".into(),
            kind: Kind::Terminal,
            host: "local".into(),
            workspace: "work".into(),
            handles: vec![],
            staged: None,
        };
        let lease = Chat::resolved(prefs.resolved())
            .create(&j, s, "owner", None, false)
            .unwrap();
        j.inspect(&lease.id).unwrap().kind
    };
    for (surface, expected) in [("chat", Kind::Chat), ("terminal", Kind::Terminal)] {
        prefs.save("chat.default_surface", surface);
        // SET-CHAT-DEFAULT-SURFACE
        assert_eq!(create(), expected);
    }
    for (surface, expected) in [("chat", Kind::Chat), ("terminal", Kind::Terminal)] {
        prefs.save("chat.per_agent_surface", &format!("{{claude='{surface}'}}"));
        // SET-CHAT-PER-AGENT-SURFACE
        assert_eq!(create(), expected);
    }
}

#[test]
fn live_pane_restoration() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("panes");
    let mut registry = Registry::default();
    registry
        .register(
            "p".into(),
            Pane {
                session: "s".into(),
                chord: Some("ctrl-a".into()),
                config: None,
                revision: 1,
                subagent: None,
            },
            |_, _| true,
        )
        .unwrap();
    registry.save(&path).unwrap();
    // SET-CHAT-RESUME-ON-RESTART
    toggle("resume_on_restart", |c| {
        c.restore(&path, |_, _| true).unwrap().get("p").is_some()
    });
}

fn delivered(key: &str, allowed: &str, blocked: &str, outside_set: bool) {
    let prefs = Prefs::new();
    let mut engine = StatusEngine::default();
    assert!(engine.register(
        PaneOwner {
            id: "a".into(),
            workspace: WorkspaceRef {
                host: "h".into(),
                worktree_id: "w".into()
            },
            provider: Some(Tier1Agent::Pi),
            pid: None,
            session_id: Some("session".into()),
            launch_token: "private".into(),
            structured: true,
            local: true
        },
        0
    ));
    let mut row = engine.snapshot().rows.remove(0);
    row.attention_state = AttentionState::Review;
    row.turn_id = Some("turn".into());
    for (value, expected) in [(allowed, true), (blocked, false)] {
        prefs.save(&format!("attention.{key}"), value);
        let mut router = Router::default();
        router.apply_preferences(&prefs.resolved());
        let decision = router.route(
            &row,
            Context {
                outside_set,
                ..Default::default()
            },
            false,
            1,
        );
        assert_eq!(decision.phone.is_some(), expected, "{key}={value}");
    }
}
#[test]
fn phone_notifications() {
    // SET-NOTIFICATIONS-ENABLED
    delivered("enabled", "true", "false", false);
    // SET-NOTIFICATIONS-MUTED-SOURCES
    delivered("muted_hosts", "['other']", "['h']", false);
    // SET-NOTIFICATIONS-MUTED-WORKSPACES
    delivered("muted_workspaces", "false", "true", false);
    // SET-NOTIFICATIONS-NOTIFY-HIDDEN-WORKSPACES
    delivered("call_outside_set", "always", "never", true);
}

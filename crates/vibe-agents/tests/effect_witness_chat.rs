#![deny(unsafe_code)]
use std::{fs, process::Command};
use vibe_agents::{
    chat::{
        preferences::*,
        view_bridge::{Pane, Registry},
    },
    sessions::{
        history::{self, Entry, Index},
        journal::Journal,
        session::{Kind, Session},
    },
};
fn chat(s: &str) -> Chat {
    Chat::resolved(toml::from_str(s).unwrap())
}
fn toggle(key: &str) -> [Chat; 2] {
    [false, true].map(|b| chat(&format!("chat.{key}={b}")))
}
fn render(c: Chat) -> Vec<String> {
    c.transcript(
        Turn {
            text: "turn",
            unread: true,
            pr: Some("PR42"),
            diff: Some("+4"),
            visual: Some("diagram"),
            ci: "red\ngreen",
        },
        160,
    )
}
#[test]
// effect-witness: SET-CHAT-OPENED-PULL-REQUESTS
fn pr_card() {
    assert_eq!(
        toggle("opened_pull_requests").map(|c| render(c).contains(&"PR42".into())),
        [false, true]
    )
}
#[test]
// effect-witness: SET-CHAT-TURN-DIFF-SUMMARY
fn diff_card() {
    assert_eq!(
        toggle("turn_diff_summary").map(|c| render(c).contains(&"+4".into())),
        [false, true]
    )
}
#[test]
// effect-witness: SET-CHAT-INLINE-VISUALS
fn visual() {
    assert_eq!(
        toggle("inline_visuals").map(|c| render(c).contains(&"diagram".into())),
        [false, true]
    )
}
#[test]
// effect-witness: SET-CHAT-MARK-NEW-MESSAGES
fn divider() {
    assert_eq!(
        toggle("mark_new_messages").map(|c| render(c)[0].clone()),
        ["turn", "── ● ──"]
    )
}
#[test]
// effect-witness: SET-CHAT-CI-RESULT-LINES
fn ci() {
    assert_eq!(
        toggle("ci_result_lines").map(|c| render(c).contains(&"green".into())),
        [false, true]
    )
}
#[test]
// effect-witness: SET-CHAT-WIDTH
fn wrapping() {
    assert_eq!(
        ["comfortable", "wide", "full"].map(|w| chat(&format!("chat.width='{w}'"))
            .transcript(
                Turn {
                    text: &"A".repeat(161),
                    ..Default::default()
                },
                200
            )
            .len()),
        [3, 2, 1]
    )
}
#[test]
// effect-witness: SET-CHAT-COMPOSER-DETAILS
fn metadata() {
    assert_eq!(
        toggle("composer_details").map(|c| c.compose("hi", "Claude")),
        ["hi", "hi\nClaude"]
    )
}
#[test]
// effect-witness: SET-CHAT-COMPOSER-MARKDOWN
fn markup() {
    assert_eq!(
        toggle("composer_markdown").map(|c| c.compose("hi:::visual", "")),
        ["hi:::visual", "hi"]
    )
}
fn submit(c: Chat, busy: bool) -> Composer {
    let mut s = Composer {
        draft: "raw".into(),
        scroll_back: 9,
        ..Default::default()
    };
    c.submit(&mut s, "enter", busy, true, |text, steer| {
        assert_eq!(text, "raw");
        assert_eq!(busy, steer);
        true
    });
    s
}
#[test]
// effect-witness: SET-CHAT-QUEUE-FOLLOW-UPS
fn queue() {
    assert_eq!(
        toggle("queue_follow_ups").map(|c| submit(c, true).pending.len()),
        [0, 1]
    )
}
#[test]
// effect-witness: SET-CHAT-SCROLL-TO-LATEST-ON-SEND
fn scroll() {
    assert_eq!(
        toggle("scroll_to_latest_on_send").map(|c| submit(c, false).scroll_back),
        [9, 0]
    )
}
#[test]
// effect-witness: SET-CHAT-SEND-SHORTCUT
fn enter() {
    assert_eq!(
        ["enter", "mod-enter"]
            .map(|k| submit(chat(&format!("chat.send_shortcut='{k}'")), false).draft),
        ["", "raw\n"]
    )
}
fn title(c: Chat, agent: &str) -> String {
    c.title(agent, "task", |a, p| Some(format!("{a}:{p}")))
        .unwrap_or_default()
}
#[test]
// effect-witness: SET-CHAT-AUTO-NAME
fn names() {
    assert_eq!(
        toggle("auto_name").map(|c| title(c, "codex")),
        ["", "codex:task"]
    )
}
#[test]
// effect-witness: SET-CHAT-ANTIGRAVITY-NAMING
fn antigravity() {
    assert_eq!(
        [false, true].map(|b| title(
            chat(&format!("chat.auto_name=true\nchat.antigravity_naming={b}")),
            "antigravity"
        )),
        ["", "antigravity:task"]
    )
}
#[test]
// effect-witness: SET-CHAT-NAMING-RECIPE
fn recipe() {
    assert_eq!(
        ["own", "codex"].map(|r| title(
            chat(&format!(
                "chat.auto_name=true\nchat.naming_recipe.target_agent='{r}'"
            )),
            "claude"
        )),
        ["claude:task", "codex:task"]
    )
}
#[test]
// effect-witness: SET-CHAT-PROMPT-SUGGESTIONS
fn native() {
    assert_eq!(
        toggle("prompt_suggestions").map(|c| c.suggestion(
            "codex",
            Some("test".into()),
            |_| panic!()
        )),
        [None, Some("test".into())]
    )
}
fn suggest(extra: &str) -> Option<String> {
    chat(&format!("chat.prompt_suggestions=true\n{extra}"))
        .suggestion("codex", None, |p| Some(format!("ask {p}")))
}
#[test]
// effect-witness: SET-CHAT-PROMPT-SUGGESTIONS-FALLBACK
fn fallback() {
    assert_eq!(
        [false, true].map(|b| suggest(&format!("chat_prompt_suggestions_fallback={b}"))),
        [None, Some("ask codex".into())]
    )
}
#[test]
// effect-witness: SET-CHAT-PROMPT-SUGGESTION-PREDICTOR
fn predictor() {
    assert_eq!(
        ["own", "claude"].map(|a| suggest(&format!(
            "chat_prompt_suggestions_fallback=true\nchat_prompt_suggestions_agent.agent='{a}'"
        ))
        .unwrap()),
        ["ask codex", "ask claude"]
    )
}
#[test]
// effect-witness: SET-CHAT-AUTO-CONTINUE-USAGE-LIMIT
fn reset() {
    assert_eq!(
        toggle("auto_continue_usage_limit").map(|c| {
            let mut n = 0;
            c.after_reset(|| n += 1);
            n
        }),
        [0, 1]
    )
}
fn tick(c: Chat, idle: Option<usize>) -> (bool, bool) {
    let (mut stopped, mut compact) = (false, false);
    c.maintenance("claude", idle, 200001, || stopped = true, || compact = true);
    (stopped, compact)
}
#[test]
// effect-witness: SET-CHAT-IDLE-STOP-MINUTES
fn stop() {
    assert_eq!(
        [0, 15].map(|m| tick(chat(&format!("chat.idle_stop_minutes={m}")), Some(20))),
        [(false, true), (true, false)]
    )
}
#[test]
// effect-witness: SET-CHAT-IDLE-COMPACTION
fn idle() {
    assert_eq!(
        toggle("idle_compaction").map(|c| tick(c, Some(3)).1),
        [false, true]
    )
}
#[test]
// effect-witness: SET-CHAT-BACKGROUND-COMPACTION
fn background() {
    assert_eq!(
        toggle("background_compaction").map(|c| tick(c, None).1),
        [false, true]
    )
}
#[test]
// effect-witness: SET-CHAT-CLAUDE-ARTIFACT-TOOL
fn tool() {
    assert_eq!(
        toggle("claude_artifact_tool").map(|c| {
            let mut tools = vec![];
            c.register_tools("claude", |t| tools.push(t.to_owned()));
            tools
        }),
        [vec![], vec!["Artifact".to_owned()]]
    )
}
fn command(c: Chat) -> Command {
    let mut cmd = Command::new("claude");
    c.prepare(&mut cmd, "claude", &[("PROJECT".into(), "abc".into())]);
    cmd
}
#[test]
// effect-witness: SET-CHAT-INHERIT-SHELL-ENV
fn inheritance() {
    assert_eq!(
        toggle("inherit_shell_env").map(|c| command(c).get_envs().count()),
        [0, 1]
    )
}
#[test]
// effect-witness: SET-CHAT-SHELL-ENV-VARIABLES
fn allowlist() {
    assert_eq!(
        ["OTHER", "PROJECT"].map(|b| command(chat(&format!(
            "chat.inherit_shell_env=false\nchat.shell_env_variables=['{b}']"
        )))
        .get_envs()
        .count()),
        [0, 1]
    )
}
#[test]
// effect-witness: SET-CHAT-PERMISSION-MODE
fn permissions() {
    assert_eq!(
        ["own", "ask"].map(|p| command(chat(&format!("permission_default='{p}'")))
            .get_args()
            .count()),
        [0, 2]
    )
}
#[test]
// effect-witness: SET-CHAT-REMEMBERED-SESSION-OPTIONS
fn model() {
    assert_eq!(
        ["first", "second"].map(|m| command(chat(&format!(
            "chat.remembered_session_options.claude.model='{m}'"
        )))
        .get_args()
        .last()
        .unwrap()
        .to_string_lossy()
        .into_owned()),
        ["first", "second"]
    )
}
fn create(c: Chat) -> Kind {
    let dir = tempfile::tempdir().unwrap();
    let j = Journal::open(&dir.path().join("sessions.db")).unwrap();
    let l = c
        .create(
            &j,
            Session {
                provider: "claude".into(),
                host: "local".into(),
                workspace: "work".into(),
                handles: vec![],
                kind: Kind::Terminal,
                staged: None,
            },
            "owner",
            None,
            false,
        )
        .unwrap();
    j.inspect(&l.id).unwrap().kind
}
#[test]
// effect-witness: SET-CHAT-DEFAULT-SURFACE
fn surface() {
    assert_eq!(
        ["terminal", "chat"].map(|s| create(chat(&format!("chat.default_surface='{s}'")))),
        [Kind::Terminal, Kind::Chat]
    )
}
#[test]
// effect-witness: SET-CHAT-PER-AGENT-SURFACE
fn override_surface() {
    assert_eq!(
        ["chat", "terminal"].map(|s| create(chat(&format!(
            "chat.default_surface='terminal'\nchat.per_agent_surface.claude='{s}'"
        )))),
        [Kind::Chat, Kind::Terminal]
    )
}
#[test]
// effect-witness: SET-CHAT-RESUME-ON-RESTART
fn restart() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("panes");
    let mut r = Registry::default();
    r.register(
        "p".into(),
        Pane {
            session: "s".into(),
            revision: 1,
            chord: Some("f".into()),
            config: None,
            subagent: None,
        },
        |_, _| true,
    )
    .unwrap();
    r.save(&path).unwrap();
    assert_eq!(
        toggle("resume_on_restart").map(|c| c
            .restore(&path, |_, _| true)
            .unwrap()
            .get("p")
            .is_some()),
        [false, true]
    )
}
// Isolate process-wide machine settings without unsafe environment mutation.
fn isolated(test: &str, run: impl FnOnce(&std::path::Path)) {
    if std::env::var("W2_HISTORY_CHILD").as_deref() == Ok(test) {
        run(std::path::Path::new(
            &std::env::var_os("VIBE_SETTINGS").unwrap(),
        ));
        return;
    }
    let d = tempfile::tempdir().unwrap();
    assert!(
        Command::new(std::env::current_exe().unwrap())
            .env("VIBE_SETTINGS", d.path())
            .env("W2_HISTORY_CHILD", test)
            .args(["--exact", test])
            .status()
            .unwrap()
            .success()
    )
}
#[test]
// effect-witness: SET-SESSION-HISTORY-SEARCH-ENABLED
fn history_search() {
    isolated("history_search", |dir| {
        let path = dir.join("index");
        assert_eq!(
            [false, true].map(|b| {
                fs::write(
                    dir.join("settings.toml"),
                    format!("[agents.session_history]\nsearch_enabled={b}"),
                )
                .unwrap();
                if let Some(mut i) = Index::open(&path, history::search_enabled()).unwrap() {
                    i.put(Entry {
                        id: "a".into(),
                        text: "treasure".into(),
                        ..Default::default()
                    })
                    .unwrap();
                    i.search("treasure", 1).unwrap().len()
                } else {
                    assert!(!path.exists());
                    0
                }
            }),
            [0, 1]
        )
    })
}
#[test]
// effect-witness: SET-SESSION-HISTORY-RETENTION-DAYS
fn history_retention() {
    isolated("history_retention", |dir| {
        let mut i = Index::open(&dir.join("index"), true).unwrap().unwrap();
        i.put(Entry {
            id: "a".into(),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(
            [3, 1].map(|n| {
                fs::write(
                    dir.join("settings.toml"),
                    format!("[agents.session_history]\nretention_days={n}"),
                )
                .unwrap();
                i.retain_month(172800000).unwrap()
            }),
            [0, 1]
        )
    })
}

#[test]
fn registered_defaults() {
    let lines = render(chat(""));
    for item in ["PR42", "+4", "diagram", "red", "green"] {
        assert!(lines.iter().any(|s| s == item));
    }
    assert_eq!(title(chat(""), "codex"), "codex:task");
    assert_eq!(command(chat("")).get_envs().count(), 1);
    for (mode, expected) in [("auto", "auto"), ("full-access", "bypassPermissions")] {
        assert_eq!(
            command(chat(&format!("permission_default='{mode}'")))
                .get_args()
                .last()
                .unwrap(),
            expected
        );
    }
}

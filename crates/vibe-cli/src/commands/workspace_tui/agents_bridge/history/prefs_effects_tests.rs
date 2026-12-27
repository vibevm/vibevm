#![deny(unsafe_code)]
use super::*;
use crate::commands::workspace_tui::prefs_effects_tests::World;

// witness: SET-SESSION-HISTORY-SEARCH-ENABLED
#[test]
fn search_index() {
    World::run(|w| {
        let mut view = ViewState::default();
        let snapshot = vibe_agents::StatusEngine::default().snapshot();
        for enabled in [true, false] {
            w.set("session_history.search_enabled", enabled);
            view.refresh(&snapshot, &w.0);
            assert_eq!(w.0.join("history.sqlite").is_file(), enabled);
        }
    })
}

// witness: SET-CHAT-WIDTH SET-CHAT-TURN-DIFF-SUMMARY SET-CHAT-OPENED-PULL-REQUESTS
// witness: SET-CHAT-INLINE-VISUALS SET-CHAT-CI-RESULT-LINES SET-CHAT-MARK-NEW-MESSAGES
#[test]
fn layered_chat_detail() {
    use crate::{
        cli::{AgentModeArg, PrefsArgs, PrefsSetArgs, PrefsSubcommand},
        commands::prefs,
        output,
    };
    World::run(|w| {
        let global = |key: &str, value: &str| {
            let ctx = output::Context::from_flags(true, false, None, false, AgentModeArg::Auto);
            prefs::run(
                &ctx,
                PrefsArgs {
                    command: Some(PrefsSubcommand::Set(PrefsSetArgs {
                        key: format!("agents.chat.{key}"),
                        value: value.into(),
                        layer: Some("L1".into()),
                        path: w.0.clone(),
                    })),
                },
                true,
            )
            .unwrap();
        };
        let mut v = ViewState {
            workspace: w.0.clone(),
            ..Default::default()
        };
        let snapshot = vibe_agents::StatusEngine::default().snapshot();
        let lines = "[new] answer\nPR: #123\nVisual: chart\nCI: green";
        v.refresh(&snapshot, &w.0);
        assert_eq!(v.chat.columns(160), 80);
        assert_eq!(v.chat.diff("+123"), "+123");
        assert_eq!(v.chat.filter(lines), lines);
        global("width", "wide");
        global("turn_diff_summary", "false");
        v.refresh(&snapshot, &w.0);
        assert_eq!(v.chat.columns(160), 120);
        assert_eq!(v.chat.diff("+123"), "");
        w.set("chat.width", "full");
        w.set("chat.turn_diff_summary", true);
        for (key, hidden) in [
            ("opened_pull_requests", "\nPR: #123"),
            ("inline_visuals", "\nVisual: chart"),
            ("ci_result_lines", "\nCI: green"),
            ("mark_new_messages", "[new] "),
        ] {
            let key = format!("chat.{key}");
            w.set(&key, false);
            v.refresh(&snapshot, &w.0);
            assert_eq!(v.chat.filter(lines), lines.replace(hidden, ""), "{key}");
            w.set(&key, true);
            v.refresh(&snapshot, &w.0);
            assert_eq!(v.chat.filter(lines), lines, "{key}");
        }
        assert_eq!(v.chat.columns(160), 160);
        assert_eq!(v.chat.diff("+123"), "+123");
        assert_eq!(v.chat.filter(lines), lines);
    })
}

#![deny(unsafe_code)]
use super::super::super::{Screen, WorkspaceApp, agents_stage::Request};
use super::*;
use clap::Parser;

// Exercise the same parser and command as the binary without requiring a separately
// built executable when running only the bin test target. Writes are checkout-local.
fn save(root: &std::path::Path, key: &str, value: &str) -> anyhow::Result<()> {
    let cli = crate::Cli::try_parse_from([
        "vibe",
        "prefs",
        "set",
        &format!("agents.chat.{key}"),
        value,
        "--layer",
        "L3",
        "--path",
        root.to_str().unwrap(),
    ])?;
    let crate::Command::Prefs(args) = cli.command else {
        unreachable!()
    };
    let ctx = crate::output::Context::from_flags(true, false, None, false, cli.agent_mode);
    crate::commands::prefs::run(&ctx, args, true)
}

fn frame(app: &mut WorkspaceApp) -> String {
    let mut buffer = Buffer::empty(Rect::new(0, 0, 140, 38));
    vis1b_pult_frames::backdrop(app, &mut buffer, false);
    buffer.content.iter().map(|c| c.symbol()).collect()
}

#[test]
fn saved_reply_controls() -> anyhow::Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    for (shortcut, modifier, enabled) in [
        ("enter", M::NONE, true),
        ("shift-enter", M::SHIFT, false),
        ("mod-enter", M::CONTROL, true),
    ] {
        save(root, "send_shortcut", shortcut)?;
        for key in [
            "composer_markdown",
            "composer_details",
            "scroll_to_latest_on_send",
            "prompt_suggestions",
            "queue_follow_ups",
        ] {
            save(root, key, &enabled.to_string())?;
        }
        let mut app = WorkspaceApp::new(Screen::Agents, None, root.into(), None, true);
        app.lang = UiLang::En;
        frames::seed(&mut app, Tier::T3)?;
        let row = &mut app.roster.snapshot.rows[2];
        let id = SetMember::agent(row);
        row.attention_state = AttentionState::Working;
        row.owner.local = true;
        row.lead.details.last_assistant_message =
            Some((0..80).map(|i| format!("- line-{i}\n")).collect());
        let session = app.roster.pult.stage.sessions.get_mut(&id).unwrap();
        session.local = true;
        session.root = root.into();
        session.attention = Some(AttentionState::Working);
        let press = |a: &mut WorkspaceApp, key, mods| {
            a.roster
                .pult
                .key(KeyEvent::new(key, mods), &a.roster.snapshot.rows);
        };
        press(&mut app, K::PageUp, M::NONE);
        press(&mut app, K::Char('i'), M::NONE);
        let text = frame(&mut app);
        assert!(
            text.contains(if enabled { "Markdown" } else { "Plain" }),
            "{text}"
        );
        assert_eq!(text.contains("0 chars"), enabled, "{text}");
        assert_eq!(text.contains("Summarize the changes"), enabled, "{text}");
        assert!(!text.contains("line-79"));
        let prior = app.roster.pult.stage.requests.len();
        press(&mut app, K::Char('x'), M::NONE);
        press(
            &mut app,
            K::Enter,
            if modifier == M::NONE {
                M::SHIFT
            } else {
                M::NONE
            },
        );
        assert_eq!(app.roster.pult.stage.requests.len(), prior);
        press(&mut app, K::Enter, modifier);
        if !enabled {
            assert_eq!(app.roster.pult.stage.requests.len(), prior);
            app.roster
                .pult
                .stage
                .sessions
                .get_mut(&id)
                .unwrap()
                .attention = Some(AttentionState::Idle);
            press(&mut app, K::Enter, modifier);
        }
        let Some(Request::Delivery(_, "delivery.send", data)) =
            app.roster.pult.stage.requests.pop_back()
        else {
            panic!("expected reply via stage")
        };
        assert_eq!(data["text"], "x\n");
        assert_eq!(data["submit"], true);
        let sent = frame(&mut app);
        assert_eq!(sent.contains("line-79"), enabled, "{sent}");
    }
    Ok(())
}

#![deny(unsafe_code)]
use super::super::{Screen, WorkspaceApp};
use super::{
    tests::{row, store},
    *,
};
use crate::commands::tree::tui::theme::{PaletteName, Tier};
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode::*, KeyEvent, KeyModifiers as M};
fn review() -> WorkspaceApp {
    let mut app = WorkspaceApp::new(Screen::Agents, None, "project".into(), None, true);
    let r = &mut app.roster;
    r.fixture = true;
    r.pult.now_ms = 100;
    r.inbox_active = true;
    let mut item = row("review", State::Review, 10);
    item.lead.details.last_assistant_message =
        Some("Тесты прошли. Проверьте изменения в настройках клавиатуры.".into());
    r.snapshot.rows = vec![item];
    r.marks = store(&r.snapshot);
    r.inbox.refresh(&r.snapshot, &r.marks, None, 100);
    assert!(r.inbox.suggestion_focused());
    app
}
#[test]
fn card_actions_and_bridge_own_focus() {
    for code in [Enter, Char('1'), Char('2'), Char('3'), Char(' '), Char('9')] {
        let mut app = review();
        let key = KeyEvent::new(code, M::NONE);
        let r = &mut app.roster;
        let id = EventId("review".into());
        let expected = match code {
            Enter => InboxAction::SuggestionPrimary { id },
            Char(c @ '1'..='3') => InboxAction::SuggestionOption {
                id,
                choice: c as u8 - b'0',
            },
            _ => InboxAction::Changed,
        };
        assert_eq!(
            r.inbox
                .handle(key, false, &r.snapshot, &mut r.marks, None, 100),
            expected
        );
        let mut app = review();
        assert!(app.agent_input(key, false).is_some());
        assert!(app.active == Screen::Agents && app.roster.inbox_active);
        let mark = app.roster.marks.get(&EventId("review".into())).unwrap();
        match code {
            Enter => assert!(mark.read),
            Char('1') => assert!(mark.manual_unread),
            Char('2') => assert!(mark.snoozed_until_ms.is_some()),
            Char('3') => assert!(mark.cleared),
            _ => assert!(!mark.read),
        }
    }
}
#[test]
fn shifted_subtabs_precede_prefix_and_global_tabs() {
    let mut app = review();
    for mods in [M::NONE, M::SHIFT] {
        for c in ['"', '@', '№', '#'] {
            app.roster.inbox_active = false;
            assert!(
                app.agent_input(KeyEvent::new(Char(c), mods), false)
                    .is_some()
            );
            assert!(!app.roster.pult.stage.prefix);
            assert_eq!(app.roster.inbox_active, matches!(c, '"' | '@'));
            assert!(app.active == Screen::Agents);
        }
    }
}
#[test]
fn capture_ru_t3() {
    let Some(dir) = std::env::var_os("W10_C1_FRAMES_DIR") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = review();
    let r = &mut app.roster;
    let area = Rect::new(0, 0, 120, 36);
    let theme = Theme::new(PaletteName::RosePine, Tier::T3);
    let mut buf = Buffer::empty(area);
    buf.set_style(area, theme.panel());
    r.draw(area, &mut buf, &theme, UiLang::Ru);
    let text = ansi(&buf);
    for label in ["Enter", "[1]", "[2]", "[3]", "…"] {
        assert!(text.contains(label));
    }
    std::fs::write(dir.join("03-suggestion-card-ru-T3.ansi"), text).unwrap();
    r.inbox_active = false;
    r.snapshot.rows = (0..60)
        .map(|n| {
            row(
                &format!("task-{n}"),
                if n == 0 {
                    State::Asking
                } else {
                    State::Working
                },
                n + 1,
            )
        })
        .collect();
    buf.reset();
    r.draw(area, &mut buf, &theme, UiLang::Ru);
    r.pult.key(KeyEvent::new(End, M::NONE), &r.snapshot.rows);
    buf.reset();
    r.draw(area, &mut buf, &theme, UiLang::Ru);
    let text = ansi(&buf);
    assert!(text.contains("▲ выше: 1 ждёт"), "{text}");
    std::fs::write(dir.join("04-rail-plural-ru-T3.ansi"), text).unwrap();
}
fn ansi(buf: &Buffer) -> String {
    use ratatui_crossterm::crossterm::Command;
    let mut text = String::new();
    for row in buf.content.chunks_exact(usize::from(buf.area.width)) {
        let mut previous = None;
        for cell in row {
            let style = (cell.fg, cell.bg, cell.modifier);
            if previous != Some(style) {
                text.push_str("\x1b[0m");
                use ratatui_crossterm::{IntoCrossterm, crossterm::style::SetStyle};
                SetStyle(cell.style().into_crossterm())
                    .write_ansi(&mut text)
                    .unwrap();
                previous = Some(style);
            }
            text.push_str(cell.symbol());
        }
        text.push_str("\x1b[0m\n");
    }
    text
}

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
            Enter => InboxAction::Open(r.snapshot.rows[0].owner.id.clone()),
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
        assert!(app.active == Screen::Agents);
        assert_eq!(app.roster.inbox_active, code != Enter);
        let mark = app.roster.marks.get(&EventId("review".into())).unwrap();
        match code {
            Enter | Char('1') => assert!(mark.read && !mark.manual_unread),
            Char('2') => assert!(mark.snoozed_until_ms == Some(900_100)),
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
    for label in [
        "Enter Открыть",
        "1 Прочитано · 2 Отложить 15 мин · 3 Убрать",
        "…",
    ] {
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

#[test]
fn w10_c2_frames() -> anyhow::Result<()> {
    use super::super::shell;
    let mut app = review();
    app.lang = UiLang::Ru;
    app.theme = Theme::new(PaletteName::RosePine, Tier::T3);
    let r = &mut app.roster;
    r.snapshot.rows[0].lead.details.last_assistant_message = Some("Тесты прошли. Проверьте изменения в настройках клавиатуры и в списке доступных сочетаний клавиш.".into());
    r.snapshot.rows.push(row("build", State::Asking, 20));
    r.snapshot.rows.push(row("docs", State::Asking, 30));
    r.marks = store(&r.snapshot);
    let st = &mut r.pult.stage;
    st.sync(&r.snapshot.rows);
    for (id, name) in st
        .order
        .iter()
        .zip(["Проверка кода", "Сборка", "Документация"])
    {
        st.sessions.get_mut(id).unwrap().title = name.into();
    }
    st.paused = Some("pressure".into());
    for (i, (name, expected)) in [
        (
            "01-paused-banner",
            "Автоматизации на паузе: высокая нагрузка · пропущено 3 запуска",
        ),
        (
            "02-resume-prompt-n3",
            "Пропущенные на паузе запуски не выполнятся: 3",
        ),
        ("03-resume-prompt-n0", "Enter — да"),
        (
            "04-review-card-focused",
            "1 Прочитано · 2 Отложить 15 мин · 3 Убрать",
        ),
        ("05-inbox-truncated-row", "Тесты прошли."),
    ]
    .into_iter()
    .enumerate()
    {
        let st = &mut app.roster.pult.stage;
        st.confirm_resume = matches!(i, 1 | 2);
        st.paused_pending = if i < 2 { 3 } else { 0 };
        if i >= 3 {
            st.paused = None;
        }
        app.roster.inbox.filter.state = if i == 3 { Some(State::Review) } else { None };
        let mut b = Buffer::empty(Rect::new(0, 0, 120, 36));
        shell::draw(b.area, &mut b, &mut app);
        let text = b
            .content
            .chunks_exact(120)
            .map(|row| row.iter().map(|c| c.symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(text.contains(expected), "{text}");
        if i == 0 {
            assert!(text.contains("К — возобновить"), "{text}");
        }
        if i == 2 {
            assert!(!text.contains("Пропущенные на паузе"));
        }
        if i == 3 {
            assert!(
                text.contains("Enter Открыть")
                    && text.contains("Проверка кода · к проверке")
                    && text.contains("…"),
                "{text}"
            );
        }
        if let Some(dir) = std::env::var_os("W10_C2_FRAMES_DIR").map(std::path::PathBuf::from) {
            std::fs::create_dir_all(&dir)?;
            std::fs::write(dir.join(format!("{name}-ru-T3.ansi")), ansi(&b))?;
        }
    }
    Ok(())
}

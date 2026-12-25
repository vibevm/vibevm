#![deny(unsafe_code)]
use super::*;
use ratatui_core::buffer::Buffer;
pub(super) fn ansi(buf: &Buffer) -> String {
    use ratatui_core::style::{Color, Modifier};
    use std::fmt::Write;
    let mut ansi = String::new();
    for row in buf.content.chunks(buf.area.width as usize) {
        let mut last = None;
        for cell in row {
            if last != Some(cell.style()) {
                last = Some(cell.style());
                ansi.push_str("\x1b[0m");
                for (code, color) in [(38, cell.fg), (48, cell.bg)] {
                    match color {
                        Color::Rgb(r, g, b) => write!(ansi, "\x1b[{code};2;{r};{g};{b}m").unwrap(),
                        Color::Indexed(i) => write!(ansi, "\x1b[{code};5;{i}m").unwrap(),
                        _ => (),
                    }
                }
                for (flag, code) in [
                    (Modifier::BOLD, 1),
                    (Modifier::UNDERLINED, 4),
                    (Modifier::REVERSED, 7),
                ] {
                    if cell.modifier.contains(flag) {
                        write!(ansi, "\x1b[{code}m").unwrap();
                    }
                }
            }
            ansi.push_str(cell.symbol());
        }
        ansi.push_str("\x1b[0m\n");
    }
    ansi
}

use super::super::{
    Screen,
    agents_pult::Pult,
    search_everywhere::{Category, Item, Match, SearchState, Target as SearchTarget},
    search_render,
};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::{PaletteName, Role, Theme, Tier},
        ui::system::wrap::truncate_tail,
    },
};
pub(super) fn fold21(fixture: fn() -> Pult) {
    let Some(dir) = std::env::var_os("FOLD21_C1_FRAMES_DIR").map(std::path::PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    let save = |p: &mut Pult, name: &str| {
        let r = Rect::new(0, 0, 120, 36);
        let mut buf = Buffer::empty(r);
        p.render(
            &mut buf,
            r,
            &Theme::new(PaletteName::RosePine, Tier::T3),
            UiLang::Ru,
            &[],
        );
        let ansi = ansi(&buf);
        std::fs::write(dir.join(name), ansi).unwrap();
    };
    let mut p = fixture();
    p.stage.ru = true;
    p.stage.link = Some(p.stage.hits(false)[1].clone());
    p.stage.settings.load_link_preview = false;
    p.stage.menu_link();
    save(&mut p, "01-link-menu-ru-T3.ansi");
    let mut p = fixture();
    p.stage.ru = true;
    p.stage
        .settings
        .grants
        .extend(["claude".into(), "codex".into()]);
    let mut page = settings::Page {
        tab: 5,
        row: 5,
        ..Default::default()
    };
    page.key(K::Enter, &mut p.stage.settings);
    p.stage.page = Some(page);
    save(&mut p, "02-grants-reset-prompt-ru-T3.ansi");
}
fn fixture(ru: bool, area: Rect, b: &mut Buffer, t: &Theme) -> (Stage, Id) {
    let mut st = Stage {
        ru,
        ..Default::default()
    };
    let id = Id::Agent(vibe_agents::sets::HostQualifiedId {
        host: "local".into(),
        id: "agent-1".into(),
    });
    let mut term = Terminal::new(area.width as usize, (area.height - 1) as usize, 10);
    term.feed(b"  Bash(cargo test -p auth retry)\r\n    running 6 tests\r\n    test retry::backoff_caps ... ok\r\n    test retry::gives_up_after_6 ... FAILED\r\n\r\n    src/auth/retry.rs:131:9\r\n    assertion failed: attempts <= 6\r\n\r\n  Update src/auth/client.rs:48\r\n    let delay = backoff(attempt);\r\n\r\n  See https://example.org/retry\r\n\r\n  Test src/auth/retry_test.rs:55\r\n    expected: 6 attempts, actual: 7");
    let s = Session {
        shell: true,
        hosted: true,
        title: "auth-retry".into(),
        branch: "feat/auth-retry".into(),
        attention: Some(vibe_agents::AttentionState::Asking),
        ..Default::default()
    };
    s.display.draw(
        &term,
        b,
        Rect::new(area.x, area.y + 1, area.width, area.height - 1),
        &st.settings.appearance,
        true,
        t.tier() == Tier::T0,
        ru,
    );
    st.sessions.insert(
        id.clone(),
        Session {
            terminal: Some(Arc::new(Mutex::new(term))),
            ..s
        },
    );
    st.order.push(id.clone());
    st.place(id.clone(), 1, false);
    st.layout.area = area;
    st.layout.rail = false;
    (st, id)
}
fn search(l: UiLang) -> SearchState {
    let mut state = SearchState::default();
    state.open(Screen::Agents, false, vec![]);
    state.query = "retry".into();
    let id = super::super::agents_search::Identity {
        host: "local".into(),
        worktree: "feat/auth-retry".into(),
        group: "auth".into(),
        tab: "1".into(),
        agent: "auth-retry".into(),
        session: None,
    };
    let rows = [
        ("auth-retry", 0),
        ("cargo test -p auth retry -- --nocapture", 6),
        (
            "test retry::gives_up_after_6 ... FAILED: expected at most six attempts before returning a timeout",
            7,
        ),
        ("thread panicked at src/auth/retry.rs:131:9", 7),
        (
            "retry delay doubled after a transient error from the authorization server; next attempt in 800ms",
            8,
        ),
        ("Updated src/auth/retry.rs (+4 -2)", 9),
        ("test retry::backoff_caps ... ok", 10),
    ];
    state.matches = rows
        .into_iter()
        .map(|(title, turn)| {
            let at = title.find("retry").unwrap();
            let subtitle = if turn == 0 {
                l.tr("waiting for you", "ждёт вас").into()
            } else {
                format!("auth-retry · {} {turn}", l.tr("turn", "ход"))
            };
            Match {
                item: Item {
                    title: title.into(),
                    category: if turn == 0 {
                        Category::Agents
                    } else {
                        Category::Log
                    },
                    target: SearchTarget::Agent(id.clone()),
                    aliases: vec![],
                    subtitle,
                },
                highlights: vec![(at, at + 5)],
                score: 1,
                recent: false,
            }
        })
        .collect();
    state.selected = 2;
    state
}
fn draw(b: &mut Buffer, t: &Theme, x: u16, y: u16, text: &str, role: Role) {
    b.set_string(
        x,
        y,
        truncate_tail(text, (b.area.right() - x).into(), t.tier()),
        t.role_fg(role),
    );
}
#[test]
fn supplementary_frames() {
    let Some(dir) = std::env::var_os("VIS1_FRAMES_DIR").map(PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    for (l, tier, w, h) in [
        (UiLang::Ru, Tier::T3, 120, 36),
        (UiLang::En, Tier::T3, 120, 36),
        (UiLang::Ru, Tier::T0, 120, 36),
        (UiLang::Ru, Tier::T3, 64, 24),
    ] {
        let ru = l == UiLang::Ru;
        let t = Theme::new(PaletteName::RosePine, tier);
        let save = |name: &str, b: &Buffer| {
            let lang = if ru { "ru" } else { "en" };
            std::fs::write(
                dir.join(format!("{name}-{lang}-{tier:?}-{w}x{h}.ansi")),
                ansi(b),
            )
            .unwrap();
        };
        let all = Rect::new(0, 0, w, h);
        let mut base = Buffer::empty(all);
        base.set_style(all, t.panel());
        let x = if w > 90 { 30 } else { 0 };
        let area = Rect::new(x, 4, w - x, h - 7);
        draw(
            &mut base,
            &t,
            1,
            0,
            l.tr("vibevm  >  Agents  >  Desk", "vibevm  >  Агенты  >  Пульт"),
            Role::Text,
        );
        draw(
            &mut base,
            &t,
            1,
            1,
            l.tr(
                "1 Agents   2 Files   3 Tree   4 Log   5 Tasks",
                "1 Агенты   2 Файлы   3 Дерево   4 Журнал   5 Задачи",
            ),
            Role::Iris,
        );
        draw(
            &mut base,
            &t,
            1,
            3,
            l.tr(
                "F9 | Agent    Text    View    Review",
                "F9 | Агент    Текст    Вид    Проверка",
            ),
            Role::Subtext,
        );
        if x > 0 {
            base.set_style(Rect::new(0, 4, x, h - 7), t.surface_band());
            draw(&mut base, &t, 1, 4, l.tr("Roster", "Состав"), Role::Text);
            for (i, n) in ["auth-retry", "ui-polish", "migrate-db", "docs-fix"]
                .iter()
                .enumerate()
            {
                draw(
                    &mut base,
                    &t,
                    2,
                    6 + i as u16 * 3,
                    n,
                    if i < 2 { Role::Love } else { Role::Foam },
                );
            }
        }
        draw(
            &mut base,
            &t,
            x + 1,
            4,
            "auth-retry · feat/auth-retry",
            Role::Iris,
        );
        draw(
            &mut base,
            &t,
            1,
            h - 1,
            l.tr(
                "F1 Search   F2 Send   F9 Menu   F10 Close",
                "F1 Поиск   F2 Отправить   F9 Меню   F10 Закрыть",
            ),
            Role::Subtext,
        );
        let (mut st, id) = fixture(ru, area, &mut base, &t);
        let mut b = base.clone();
        st.hint_key(KeyEvent::new(K::Char(';'), M::NONE));
        assert!(st.hints.is_some());
        st.draw_hint_overlay(&mut b, area, &t);
        st.draw_hint_status(&mut b, Rect::new(0, h - 3, w, 1), &t);
        save("m4-hints", &b);
        let mut b = base.clone();
        st.hints = None;
        st.link = Some(
            st.hits(false)
                .into_iter()
                .find(|h| h.raw.contains("retry.rs:131"))
                .unwrap(),
        );
        st.menu_link();
        st.draw_link_overlay(&mut b, area, &t);
        draw(
            &mut b,
            &t,
            1,
            h - 3,
            l.tr(
                "Tab next link · Enter open · C copy · Esc",
                "Tab следующая ссылка · Enter открыть · С копировать · Esc",
            ),
            Role::Iris,
        );
        save("m8a-links", &b);
        let mut b = base.clone();
        st.link = None;
        st.link_popup = false;
        let quote = "if attempt >= MAX_ATTEMPTS {\n    return Err(Timeout);\n}";
        for (i, text) in [
            "cargo test -p auth retry",
            "test retry::backoff_caps ... ok",
            quote,
        ]
        .iter()
        .enumerate()
        {
            let p = vibe_agents::transfer::Provenance {
                terminal_title: Some("auth-retry".into()),
                captured_at_ms: 52020000 + i as u64 * 60000,
                ..Default::default()
            };
            st.pocket
                .capture(vibe_agents::transfer::Fragment::output(text, None, p))
                .unwrap();
        }
        st.compose(Some((
            l.tr(
                "auth-retry · turn 9 · retry.rs:131",
                "auth-retry · ход 9 · retry.rs:131",
            )
            .into(),
            quote.into(),
        )));
        let m = st.message.as_mut().unwrap();
        m.mode = 1;
        m.draft = l
            .tr(
                "Use the same retry limit in the client.",
                "Добавь такой же предел попыток в клиент.",
            )
            .into();
        let s = st.sessions.get_mut(&id).unwrap();
        s.title = "docs-fix".into();
        s.attention = Some(vibe_agents::AttentionState::Idle);
        st.draw_message_overlay(&mut b, Rect::new(0, 4, w, h - 7), &t);
        save("m5-compose", &b);
        s_restore(&mut st, &id);
        let mut b = Buffer::empty(all);
        b.set_style(all, t.panel());
        draw(
            &mut b,
            &t,
            0,
            0,
            l.tr(
                "F9 | File    Edit    View    Navigate    Agent",
                "F9 | Файл    Правка    Вид    Переход    Агент",
            ),
            Role::Subtext,
        );
        draw(&mut b, &t, 2, 2, "src/auth/retry.rs", Role::Subtext);
        for (i, line) in [
            "pub fn retry(attempt: u32) -> Result<(), Error> {",
            "    let delay = backoff(attempt);",
            "    if attempt >= MAX_ATTEMPTS {",
            "        return Err(Timeout);",
            "    }",
            "    schedule(delay)",
            "}",
        ]
        .iter()
        .enumerate()
        {
            let y = i as u16 + 5;
            if i == 2 {
                b.set_style(Rect::new(0, y, w, 1), t.code_added_bg());
            }
            draw(
                &mut b,
                &t,
                2,
                y,
                &format!("{}   {line}", 129 + i),
                Role::Text,
            );
        }
        st.origin_bar(all, &mut b, &t, &id, Some(44));
        save("m8b-editor", &b);
        let mut b = base;
        search_render::draw(all, &mut b, &search(l), &t, l);
        save("m9-search", &b);
    }
}
fn s_restore(st: &mut Stage, id: &Id) {
    let s = st.sessions.get_mut(id).unwrap();
    s.title = "auth-retry".into();
    s.attention = Some(vibe_agents::AttentionState::Asking);
}

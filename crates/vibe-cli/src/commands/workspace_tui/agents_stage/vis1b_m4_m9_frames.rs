#![deny(unsafe_code)]
use super::*;
use ratatui_core::buffer::Buffer;
use unicode_width::UnicodeWidthStr;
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
    Screen, WorkspaceApp,
    agents_pult::Pult,
    search_everywhere::{Category, Item, Match, SearchState, Target as SearchTarget},
    search_render,
};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::{PaletteName, Role, Theme, Tier},
        ui::editor_chrome::*,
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
#[path = "vis1b_m4_m9_shell.rs"]
mod shell;

fn footer(
    b: &mut Buffer,
    t: &Theme,
    l: UiLang,
    parts: &[(&str, Role)],
    keys: &[(&str, &str)],
    editor: bool,
) {
    let a = Rect::new(0, b.area.height - 2, b.area.width, 1);
    let segments = parts
        .iter()
        .map(|&(text, role)| StatusSegmentStyled {
            text: text.into(),
            role: Some(role),
            bold: false,
        })
        .collect::<Vec<_>>();
    let (left, right) = if editor {
        (l.tr("Text", "Текст"), l.tr("Tree", "Дерево"))
    } else {
        (l.tr("Desk", "Пульт"), l.tr("Agent", "Агент"))
    };
    draw_agents_status(
        a,
        &segments,
        Some(&ModeToggle {
            left: left.into(),
            right: right.into(),
            right_active: false,
        }),
        t,
        b,
    );
    if !keys.is_empty() {
        draw_agents_fkeys(Rect { y: a.y + 1, ..a }, keys, t, b);
    }
}
#[test]
fn supplementary_frames() {
    let Some(dir) = std::env::var_os("VIS1_FRAMES_DIR").map(PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("vibevm");
    std::fs::create_dir_all(&root).unwrap();
    for (l, tier, w, h) in [
        (UiLang::Ru, Tier::T3, 120, 36),
        (UiLang::En, Tier::T3, 120, 36),
        (UiLang::Ru, Tier::T0, 120, 36),
        (UiLang::Ru, Tier::T3, 64, 24),
    ] {
        let ru = l == UiLang::Ru;
        let t = Theme::new(PaletteName::MisanthropicDark, tier);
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
        let mut app = WorkspaceApp::new(Screen::Agents, None, root.clone(), None, true);
        app.lang = l;
        app.theme = Theme::new(PaletteName::MisanthropicDark, tier);
        let id = shell::pult(&mut app, &mut base);
        let st = &mut app.roster.pult.stage;
        let body = st.sizes[&id];
        let mut b = base.clone();
        st.link = Some(
            st.hits(false)
                .into_iter()
                .find(|h| h.raw.contains("retry.rs:131"))
                .unwrap(),
        );
        st.settings.load_link_preview = false;
        st.menu_link();
        st.draw_link_overlay(&mut b, body, &t);
        shell::note(
            &mut b,
            &t,
            l.tr(
                "Tab next link · Enter open · C copy · Esc",
                "Tab следующая ссылка · Enter открыть · С копировать · Esc",
            ),
        );
        footer(
            &mut b,
            &t,
            l,
            &[
                ("auth-retry", Role::Text),
                (l.tr("waiting 0:42", "ждёт вас 0:42"), Role::Love),
                (
                    l.tr("link: file, line 131", "ссылка: файл, строка 131"),
                    Role::Iris,
                ),
            ],
            &[],
            false,
        );
        save("m8a-links", &b);
        st.link = None;
        st.link_popup = false;
        let mut b = base.clone();
        st.compose(Some((
            l.tr(
                "auth-retry · turn 9 · retry.rs:131",
                "auth-retry · ход 9 · retry.rs:131",
            )
            .into(),
            shell::QUOTE.into(),
        )));
        let m = st.message.as_mut().unwrap();
        m.mode = 1;
        m.draft = l
            .tr(
                "Use the same retry limit in the client.",
                "Добавь такой же предел попыток в клиент.",
            )
            .into();
        st.draw_message_overlay(&mut b, Rect::new(0, 4, w, h - 7), &t);
        shell::note(
            &mut b,
            &t,
            l.tr(
                "Message: 1 recipient · 1 quote",
                "Сообщение: 1 получатель · 1 цитата",
            ),
        );
        footer(
            &mut b,
            &t,
            l,
            &[
                (l.tr("Message", "Сообщение"), Role::Text),
                ("auth-retry", Role::Subtext),
                (st.message.as_ref().unwrap().action(ru), Role::Iris),
            ],
            &[
                ("F2", l.tr("Send", "Отправить")),
                ("F5", l.tr("To", "Кому")),
                ("F6", l.tr("Pocket", "Карман")),
                ("F10", l.tr("Close", "Закрыть")),
            ],
            false,
        );
        save("m5-compose", &b);
        st.message = None;
        let mut b = Buffer::empty(all);
        shell::editor(&mut app, &mut b, &id);
        save("m8b-editor", &b);
        let mut b = base.clone();
        let results = search(l);
        search_render::draw(Rect::new(0, 0, w, h - 3), &mut b, &results, &t, l);
        shell::note(
            &mut b,
            &t,
            l.tr(
                "Search everywhere: agents and log lines",
                "Поиск везде: агенты и строки лога",
            ),
        );
        footer(
            &mut b,
            &t,
            l,
            &[
                (l.tr("Search everywhere", "Поиск везде"), Role::Text),
                ("retry", Role::Text),
                (l.tr("7 matches", "7 совпадений"), Role::Subtext),
                (l.tr("category: All", "категория: Все"), Role::Subtext),
            ],
            &[
                ("F1", l.tr("Search", "Поиск")),
                ("F2", l.tr("Keys", "Клавиши")),
                ("F10", l.tr("Close", "Закрыть")),
            ],
            false,
        );
        save("m9-search", &b);
        b = base;
        pair(&mut app.roster.pult.stage, &mut b, &t, l);
        save("m4-hints", &b);
    }
}

fn pair(st: &mut Stage, b: &mut Buffer, t: &Theme, l: UiLang) {
    use crate::commands::tree::tui::ui::system::panel::{ChromePanelSpec, Panel};
    use ratatui_core::text::Line;
    let (w, h) = (b.area.width, b.area.height);
    let wide = w >= 100;
    let ascii = t.tier() == Tier::T0;
    let top = if wide { 4 } else { 2 };
    let rail = if wide { 26 } else { 0 };
    let a = Rect::new(0, top, w, h - top - 3);
    for y in top..h - 3 {
        for x in 0..w {
            b[(x, y)].reset();
        }
    }
    b.set_style(a, t.base());
    if wide {
        shell::compact(b, t, l);
    }
    let area = Rect::new(rail, top, w - rail, h - top - 3);
    st.layout.area = area;
    st.layout.framed = true;
    assert!(st.layout.preset(Preset::Pair(Some(if wide {
        layout::Axis::Across
    } else {
        layout::Axis::Down
    }))));
    let other = st
        .sessions
        .iter()
        .find(|(_, s)| s.title == "ui-polish")
        .unwrap()
        .0
        .clone();
    st.place(other, 2, false);
    st.layout.focus(1);
    st.layout.rail = false;
    for (slot, cell) in st.layout.geometry() {
        let left = slot == 1;
        let id = &st.layout.view.slots[&slot];
        let session = st.sessions.get_mut(id).unwrap();
        let provider = if left { "claude" } else { "codex" };
        let timer = if left { "0:51" } else { "3:19" };
        let title = if wide {
            format!(
                " {} {} · {provider} ",
                if ascii { "!" } else { "◆" },
                session.title
            )
        } else {
            format!(" {} ", session.title)
        };
        let pane = Rect::new(cell.x - 2, cell.y, cell.width + 4, cell.height + 1);
        let inner = Panel::paint_chrome(
            pane,
            ChromePanelSpec {
                left_title: Line::styled(title, t.role_fg_bold(Role::Text)),
                right_title: Some(Line::styled(
                    format!(" {} {timer} ", l.tr("waiting", "ждёт")),
                    t.role_fg(Role::Love),
                )),
                bottom_right: None,
                border_style: if left { t.role_fg(Role::Iris) } else { t.dim() },
                bg: t.base(),
                rounded: true,
                focused: left,
                inset_x: 1,
            },
            t,
            b,
        )
        .inner;
        let mut term = Terminal::new(44, 27, 10);
        let mut lines = if left {
            vec![
                "",
                "● Bash(cargo test -p auth retry)",
                "  │ running 6 tests",
                "    test retry::backoff_caps ... ok",
                "    test retry::gives_up_after_6 ... FAILED",
                "",
                "  ---- retry::gives_up_after_6 ----",
                "  thread panicked at",
                "  src/auth/retry.rs:131:9:",
                "  assertion `left == right` failed",
                "    left: 7    right: 6",
                "",
                "● The cap is off by one: attempt",
                "  counts from 0, so 7 tries happen.",
                "  Fixing the comparison on line 131.",
                "",
                "● Update src/auth/retry.rs",
                "  │ 131 -    if attempt > MAX_ATTEMPTS {",
                "    131 +    if attempt >= MAX_ATTEMPTS {",
                "",
                "* Waiting for permission…",
            ]
        } else {
            vec![
                "",
                l.tr(
                    "> Make ribbon variant 2 compact",
                    "> Сделай вариант 2 ленты компактным",
                ),
                "",
                "• Edited src/ui/ribbon.rs (+58 -12)",
                "• Ran just snapshots",
                "  └ 2 snapshots updated",
                "    tests/snapshots/ribbon_v2.snap",
                "",
                "• Commit cf3c2e1 \"ribbon: compact v2\"",
                "",
                "Variant 2 is 3 rows tall and keeps every",
                "group label. Variant 1 drops the labels.",
                "",
                "Which variant should stay: 1 or 2?",
                "",
                "▌ Ask Codex to do anything",
            ]
        };
        if !wide && left {
            lines.drain(2..6);
            lines.remove(0);
        }
        let mut text = lines.join("\r\n");
        if ascii {
            text = text
                .replace('●', "*")
                .replace('•', "-")
                .replace(['│', '▌'], "|")
                .replace('└', "+")
                .replace('…', "...");
        }
        term.feed(text.as_bytes());
        session
            .display
            .draw(&term, b, inner, &st.settings.appearance, left, ascii, st.ru);
        for (idx, line) in lines.iter().enumerate().take(inner.height.into()) {
            let role = if line.contains("FAILED") || line.contains("131 -") {
                Role::Love
            } else if line.contains("131 +") || line.ends_with("ok") {
                Role::Success
            } else if line.contains("permission") || line.starts_with("Which") {
                Role::Gold
            } else if line.contains("snapshots updated") || line.contains("Ask Codex") {
                Role::Muted
            } else {
                continue;
            };
            b.set_style(
                Rect::new(inner.x, inner.y + idx as u16, inner.width, 1),
                t.role_fg(role),
            );
        }
        session.terminal = Some(Arc::new(Mutex::new(term)));
    }
    st.hint_key(KeyEvent::new(K::Char(';'), M::NONE));
    let hits = &mut st.hints.as_mut().unwrap().hits;
    // Prioritise the failing location, its enclosing panic, and the command.
    hits.sort_by_key(|h| match h.raw.as_str() {
        s if s.contains("retry.rs:131") && !s.contains('\n') => 0,
        s if s.starts_with("----") => 1,
        s if s.starts_with("cargo") => 2,
        s if s.starts_with("The cap") => 3,
        "src/ui/ribbon.rs" => 4,
        "cf3c2e1" => 5,
        s if s.starts_with("tests/") => 6,
        _ => 7,
    });
    let alphabet = if st.ru {
        "абвгдежз"
    } else {
        "abcdefgh"
    };
    if wide {
        assert_eq!(
            hits.len(),
            8,
            "{:?}",
            hits.iter().map(|h| &h.raw).collect::<Vec<_>>()
        );
    }
    for (hit, ch) in hits.iter_mut().zip(alphabet.chars()) {
        hit.label = ch.to_string();
    }
    let count = hits.len();
    let mark = if st.ru { 'б' } else { 'b' };
    st.hint_key(KeyEvent::new(K::Tab, M::NONE));
    st.hint_key(KeyEvent::new(K::Char(mark), M::NONE));
    let marked = st
        .hints
        .as_ref()
        .unwrap()
        .hits
        .iter()
        .find(|h| h.picked)
        .unwrap();
    assert!(marked.raw.starts_with("----"));
    assert_eq!(marked.label, mark.to_string());
    st.draw_hint_overlay(b, area, t);
    for (dy, _) in marked.raw.lines().enumerate() {
        // The last column also checks padding beyond shorter lines and the nested path.
        let width = marked
            .raw
            .lines()
            .map(UnicodeWidthStr::width)
            .max()
            .unwrap();
        let cell = &b[(marked.x + width as u16 - 1, marked.y + dy as u16)];
        if t.tier() != Tier::T0 {
            assert_eq!(Some(cell.bg), t.hint_bg(true).bg);
            assert_ne!(Some(cell.bg), t.base().bg);
        }
    }
    st.draw_hint_status(b, Rect::new(0, h - 3, w, 1), t);
    footer(
        b,
        t,
        l,
        &[
            (l.tr("Hints", "Метки"), Role::Iris),
            (
                &format!(
                    "{count} {}",
                    l.tr("targets on 2 agents", "целей на 2 агентах")
                ),
                Role::Subtext,
            ),
            (
                &format!("{} {mark}", l.tr("marked:", "отмечено:")),
                Role::Success,
            ),
            (l.tr("clipboard: system", "буфер: система"), Role::Muted),
        ],
        &[],
        false,
    );
}

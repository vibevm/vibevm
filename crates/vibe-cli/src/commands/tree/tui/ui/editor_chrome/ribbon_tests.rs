#![deny(unsafe_code)]
use super::{
    contribution::*, glyphs::ChromeGlyphs, height_plan::plan, ribbon::*, ribbon_render::RibbonView,
    ribbon_tabs::*,
};
use crate::commands::{
    tg_i18n::UiLang::{self, *},
    tree::tui::{
        settings::page_prefs::{IconSet, KeyTipsMode, RibbonMode::*, RulerMode},
        theme::{PaletteName, Theme, Tier},
    },
    workspace_tui::actions_catalog::WorkspaceActionBundle,
};
use ratatui_core::{buffer::Buffer, layout::Rect, style::Color};
use ratatui_crossterm::crossterm::event::{
    Event, KeyCode, KeyCode::*, KeyEvent, KeyModifiers as M,
};
use std::{
    collections::HashSet,
    time::{Duration, Instant},
};
use vibe_actions::ActionAddr;
fn fixture<'a>(
    area: Rect,
    plan: &'a super::height_plan::HeightPlan,
    theme: &'a Theme,
    glyphs: &'a ChromeGlyphs,
    lang: UiLang,
    tips: KeyTipsMode,
) -> RibbonView<'a> {
    RibbonView {
        area,
        plan,
        theme,
        glyphs,
        lang,
        filename: "guide.md",
        tips,
        macos_option_no: false,
    }
}
struct Editor(UiLang, bool, bool);
impl EditorShellContribution for Editor {
    fn wrap_policy(&self) -> WrapPolicy {
        if self.1 {
            WrapPolicy::Prose
        } else {
            WrapPolicy::Code {
                continuation_indent: 2,
            }
        }
    }
    fn tabs(&self) -> Vec<RibbonTabSpec> {
        if self.1 {
            markdown_ribbon_tabs(self.0, true, false)
        } else {
            source_ribbon_tabs(self.0)
        }
    }
    fn view_groups(&self) -> Vec<RibbonGroupSpec> {
        if self.1 {
            markdown_view_groups(self.0)
        } else {
            source_view_groups(self.0)
        }
    }
    fn context_tab(&self, caret: CaretContext) -> Option<(ContextTabKind, RibbonTabSpec)> {
        if !self.1 {
            return None;
        }
        let kind = match caret.line {
            1 => ContextTabKind::Table,
            2 => ContextTabKind::CodeBlock,
            3 => ContextTabKind::Link,
            _ => return None,
        };
        Some((kind, markdown_context_tab(self.0, kind)?))
    }
    fn review_groups(&self) -> Vec<RibbonGroupSpec> {
        if self.2 { self.view_groups() } else { vec![] }
    }
}
pub(super) fn state() -> RibbonState {
    RibbonState::new(
        Ru,
        Full,
        &Editor(Ru, true, false),
        CaretContext::default(),
        &WorkspaceActionBundle::build(),
    )
}
fn key(k: KeyCode, m: M) -> Event {
    Event::Key(KeyEvent::new(k, m))
}
fn press(s: &mut RibbonState, k: KeyCode) -> RibbonEvent {
    s.handle(&key(k, M::NONE), Instant::now())
}
fn check(k: KeyTip, keys: &mut HashSet<char>) {
    assert!(keys.insert(k.physical));
    assert!(!k.ru.is_ascii_alphabetic());
}
#[test]
fn registered_unique_physical_keys_and_cyrillic_tips() {
    let b = WorkspaceActionBundle::build();
    for prose in [false, true] {
        for line in 0..4 {
            let s = RibbonState::new(
                Ru,
                Full,
                &Editor(Ru, prose, true),
                CaretContext {
                    line,
                    ..Default::default()
                },
                &b,
            );
            let mut tabs = HashSet::new();
            for tab in &s.tabs {
                check(tab.keytip.unwrap(), &mut tabs);
                if tab.physical() == Some('L') {
                    for action in ["width.focus", "margins.menu"] {
                        let item = tab.items().find(|c| c.action.ends_with(action)).unwrap();
                        assert_eq!(item.kind, RibbonItemKind::Menu);
                        assert_eq!(submenu(item.action).len(), 4);
                    }
                }
                if line == 2 && tab.physical() == Some('J') {
                    assert_eq!(tab.groups.len(), 2);
                    assert_eq!(tab.items().count(), 3);
                }
                let mut keys = HashSet::new();
                for c in tab.items() {
                    check(c.keytip, &mut keys);
                    let mut sub = HashSet::new();
                    let children = submenu(c.action);
                    for child in &children {
                        check(child.keytip, &mut sub)
                    }
                    for cmd in std::iter::once(c).chain(&children) {
                        let addr = ActionAddr::parse(cmd.action).unwrap();
                        if matches!(
                            cmd.action,
                            "action://vibe.editor.shell/goto.open"
                                | "action://vibe.editor.shell/markup.more"
                                | "action://vibe.editor.shell/markup.less"
                        ) {
                            continue;
                        }
                        assert!(b.registry.get(&addr).is_some(), "{addr}");
                        assert!(s.catalog.get(cmd.action).is_some(), "{addr}")
                    }
                }
            }
        }
    }
    assert!(
        !markdown_ribbon_tabs(En, false, true)[0]
            .items()
            .any(|c| matches!(c.keytip.physical, '3' | '5'))
    );
}
#[test]
fn escape_ladder_swallows_once_and_expires() {
    let mut s = state();
    for (letter, ms) in [('l', 299), ('g', 300), ('д', 301)] {
        for code in [F(9), Char('р'), Char(letter)] {
            press(&mut s, code);
        }
        assert!(matches!(
            s.focus,
            RibbonFocus::StyleGallery { .. } | RibbonFocus::Dropdown { .. }
        ));
        let time = Instant::now();
        let esc = key(Esc, M::NONE);
        for _ in 0..3 {
            assert_eq!(s.handle(&esc, time), RibbonEvent::Consumed)
        }
        assert!(!s.focused());
        assert_eq!(
            s.handle(&esc, time + Duration::from_millis(ms)),
            if ms > 300 {
                RibbonEvent::Ignored
            } else {
                RibbonEvent::Swallowed
            }
        );
        assert_eq!(
            s.handle(&esc, time + Duration::from_millis(302)),
            RibbonEvent::Ignored
        );
    }
}
#[test]
fn context_and_review_do_not_steal_focus() {
    let mut s = state();
    let home = s.active_tab;
    assert!(
        !s.tabs
            .iter()
            .any(|t| matches!(t.physical(), Some('J' | 'R')))
    );
    for line in 1..4 {
        s.refresh(
            Ru,
            &Editor(Ru, true, true),
            CaretContext {
                line,
                ..Default::default()
            },
        );
        assert_eq!(s.active_tab, home);
        assert!(s.tabs.iter().any(|t| t.physical() == Some('R')));
        if line == 1 {
            s.handle(&key(Char('j'), M::ALT), Instant::now());
        } else {
            press(&mut s, F(9));
            press(&mut s, Char('о'));
        }
        assert_eq!(s.tab().physical(), Some('J'));
        press(&mut s, Esc);
        press(&mut s, Esc);
        s.refresh(Ru, &Editor(Ru, true, false), Default::default());
    }
}
#[test]
fn all_commands_filter_and_dispatch_without_alt() {
    let mut s = state();
    press(&mut s, F(9));
    press(&mut s, F(9));
    for c in "move section up".chars() {
        press(&mut s, Char(c));
    }
    let hint = s.status_hint(Ru, true, false).unwrap();
    assert!(!hint.contains("путь:") && hint.contains("↑"), "{hint}");
    assert_eq!(
        press(&mut s, Enter),
        RibbonEvent::Invoke(ActionAddr::new("vibe.markdown.editor", "section.move.up").unwrap())
    );
    assert!(!s.focused());
}
#[test]
fn alt_paths_disabled_and_shortcut_hints() {
    let mut s = state();
    let now = Instant::now();
    s.handle(&key(Char('р'), M::ALT), now);
    press(&mut s, Tab);
    let hint = s.status_hint(Ru, false, false).unwrap();
    assert!(hint.contains("Ctrl+B · путь: F9 Р 1"), "{hint}");
    assert!(s.status_hint(Ru, true, false).unwrap().contains("Ctrl+B"));
    assert_eq!(
        press(&mut s, Char('а')),
        RibbonEvent::Invoke(ActionAddr::new("vibe.markdown.editor", "find").unwrap())
    );
    s.handle(&key(Char('h'), M::ALT), now);
    press(&mut s, Char('i'));
    assert_eq!(
        s.status_hint(Ru, false, false).unwrap(),
        "У абзаца Markdown нет отступа: четыре пробела сделают его блоком кода"
    );
    press(&mut s, Esc);
    press(&mut s, Char('д'));
    assert_eq!(
        s.handle(&key(Char('д'), M::ALT), now),
        RibbonEvent::Invoke(ActionAddr::new("vibe.editor.shell", "toggle.lock").unwrap())
    );
}
#[test]
fn m1_gallery_and_mode_hits() {
    let mut s = state();
    let theme = Theme::default();
    let glyphs = ChromeGlyphs::for_config(theme.tier(), IconSet::Full, false);
    let area = Rect::new(0, 0, 80, 24);
    let p = plan(24, Full, RulerMode::Off, 0, 0, false, false);
    let view = fixture(area, &p, &theme, &glyphs, Ru, KeyTipsMode::Tabs);
    let mut buf = Buffer::empty(area);
    for key in [Char('а'), F(9)] {
        press(&mut s, F(9));
        press(&mut s, key);
        view.draw(&mut s, &mut buf);
        assert!(s.hits.iter().any(|(_, h)| *h == RibbonHit::Sub(0)));
        for _ in 0..3 {
            press(&mut s, Esc);
        }
    }
    for k in [F(9), Char('р'), Char('д')] {
        press(&mut s, k);
    }
    view.draw(&mut s, &mut buf);
    assert_eq!(
        press(&mut s, Char('6')),
        RibbonEvent::Invoke(ActionAddr::new("vibe.markdown.editor", "six").unwrap())
    );
    view.draw(&mut s, &mut buf);
    let mut click = |s: &mut RibbonState, target| {
        use ratatui_crossterm::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
        let (r, _) = s.hits.iter().find(|(_, h)| *h == target).unwrap();
        let event = Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: r.x,
            row: r.y,
            modifiers: M::NONE,
        });
        let result = s.handle(&event, Instant::now());
        view.draw(s, &mut buf);
        result
    };
    click(&mut s, RibbonHit::Collapse);
    assert_eq!(click(&mut s, RibbonHit::Sub(1)), RibbonEvent::Mode(Compact));
    assert_eq!(
        s.handle(&key(F(9), M::SHIFT), Instant::now()),
        RibbonEvent::Mode(Tabs)
    );
    assert_eq!(
        s.handle(&key(F(1), M::CONTROL), Instant::now()),
        RibbonEvent::Mode(Compact)
    );
}
#[test]
fn headless_tiers_and_overlay() {
    let b = WorkspaceActionBundle::build();
    for lang in [Ru, En] {
        let mut s = RibbonState::new(
            lang,
            Full,
            &Editor(lang, true, false),
            Default::default(),
            &b,
        );
        for tier in [Tier::T3, Tier::T1, Tier::T0] {
            let theme = Theme::new(PaletteName::MisanthropicDark, tier);
            let glyphs = ChromeGlyphs::for_config(tier, IconSet::Full, false);
            for (w, h) in [(120, 36), (80, 24), (64, 24)] {
                for mode in [Full, Compact, Tabs, Hidden] {
                    let area = Rect::new(0, 0, w, h);
                    let mut buf = Buffer::empty(area);
                    let p = plan(h, mode, RulerMode::Off, 0, 0, false, false);
                    let view = fixture(area, &p, &theme, &glyphs, lang, KeyTipsMode::Tabs);
                    s.focus = RibbonFocus::Inactive;
                    view.draw(&mut s, &mut buf);
                    let row =
                        |b: &Buffer, y| (0..w).map(|x| b[(x, y)].symbol()).collect::<String>();
                    if mode != Hidden {
                        assert!(row(&buf, 0).contains("F9"));
                        if tier == Tier::T0 && lang == Ru {
                            assert!(row(&buf, 0).contains("[Р Главная]"), "{}", row(&buf, 0))
                        }
                    }
                    buf[(0, 5)].set_symbol("X");
                    press(&mut s, F(9));
                    view.draw(&mut s, &mut buf);
                    assert!(row(&buf, 0).contains("Esc"));
                    assert!(!row(&buf, 1).trim().is_empty());
                    assert_eq!(buf[(0, 5)].symbol(), "X");
                    if tier <= Tier::T1 {
                        assert!(buf.content.iter().all(|c| c.bg == Color::Reset))
                    }
                    assert!(s.hits.iter().any(|(_, h)| matches!(h, RibbonHit::Item(_))));
                }
            }
        }
    }
}
#[test]
fn natural_columns_keep_whole_groups_and_separate_tips() {
    let theme = Theme::new(PaletteName::RosePine, Tier::T3);
    let glyphs = ChromeGlyphs::for_config(Tier::T3, IconSet::Full, false);
    for (w, h) in [(120, 36), (80, 24), (64, 24)] {
        let area = Rect::new(0, 0, w, h);
        let mut buf = Buffer::empty(area);
        let mut s = state();
        let p = plan(h, Full, RulerMode::Off, 0, 0, false, false);
        let view = fixture(area, &p, &theme, &glyphs, Ru, KeyTipsMode::Tabs);
        s.toggles.is_dirty = true;
        let snapshot = |buf: &Buffer, s: &RibbonState| {
            let dividers = buf
                .content
                .iter()
                .enumerate()
                .filter(|(_, c)| c.symbol() == "│")
                .map(|(i, _)| i)
                .collect::<Vec<_>>();
            let buttons = s
                .hits
                .iter()
                .copied()
                .filter(|(r, _)| r.y > 0)
                .collect::<Vec<_>>();
            (dividers, buttons)
        };
        view.draw(&mut s, &mut buf);
        if w == 120 {
            let text = |y| (0..w).map(|x| buf[(x, y)].symbol()).collect::<String>();
            assert!(text(3).contains("Буфер обмена"), "{}", text(3));
            assert!(!text(2).contains('▾'), "{}", text(2));
        }
        let before = snapshot(&buf, &s);
        press(&mut s, F(9));
        view.draw(&mut s, &mut buf);
        assert_eq!(before, snapshot(&buf, &s));
        assert_eq!(
            s.status_hint(Ru, false, false).unwrap(),
            "Главная · путь: F9 Р · Enter: открыть · Esc: в текст"
        );
        let row = |b: &Buffer, y| (0..w).map(|x| b[(x, y)].symbol()).collect::<String>();
        assert!(row(&buf, 0).contains("guide.md ●  ▾"));
        assert!(!row(&buf, 1).contains("1 Ж"));
        press(&mut s, Enter);
        view.draw(&mut s, &mut buf);
        assert_eq!(before, snapshot(&buf, &s));
        let body = row(&buf, 1) + &row(&buf, 2);
        assert!(body.contains("1 Ж") && body.contains("4 З"), "{body}");
        if w == 120 {
            assert!(row(&buf, 0).contains("⋯ Все команды"));
            for word in [
                "Обычный",
                "Заголовок 1",
                "Заголовок 2",
                "Заголовок 3",
                "Заголовок 4",
            ] {
                assert!(body.contains(word), "{body}");
            }
        } else {
            assert!(!body.contains("Копировать"));
            assert_eq!(s.hit(w - 1, 1), Some(RibbonHit::All));
        }
    }
}
#[test]
fn body_tips_effects_and_context_groups() {
    use ratatui_core::style::Modifier;
    let area = Rect::new(0, 0, 120, 36);
    let p = plan(36, Full, RulerMode::Off, 0, 0, false, false);
    for tier in [Tier::T3, Tier::T0] {
        let theme = Theme::new(PaletteName::RosePine, tier);
        let glyphs = ChromeGlyphs::for_config(tier, IconSet::Full, false);
        let view = fixture(area, &p, &theme, &glyphs, Ru, KeyTipsMode::Always);
        let mut buf = Buffer::empty(area);
        let mut s = state();
        let strike = s
            .tab()
            .items()
            .position(|c| c.action.ends_with("/strike"))
            .unwrap();
        s.focus = RibbonFocus::TabBody { item_idx: strike };
        view.draw(&mut s, &mut buf);
        for (r, hit) in &s.hits {
            if matches!(hit, RibbonHit::Tab(_)) {
                assert_eq!(buf[(r.x + 1, 0)].symbol(), " ");
            }
        }
        let row = |b: &Buffer, y| (0..120).map(|x| b[(x, y)].symbol()).collect::<String>();
        let body = row(&buf, 1) + &row(&buf, 2);
        assert!(body.contains("1 Ж") && body.contains("4 З"), "{body}");
        if tier == Tier::T0 {
            let hint = s.status_hint(Ru, false, true).unwrap();
            assert!(hint.contains("Зачёркнутый"));
            continue;
        }
        for (name, effect) in [
            ("/bold", Modifier::BOLD),
            ("/italic", Modifier::ITALIC),
            ("/strike", Modifier::CROSSED_OUT),
        ] {
            let idx = s
                .tab()
                .items()
                .position(|c| c.action.ends_with(name))
                .unwrap();
            let r = s
                .hits
                .iter()
                .find(|(_, hit)| *hit == RibbonHit::Item(idx))
                .unwrap()
                .0;
            assert!(buf[(r.x + 2, r.y)].modifier.contains(effect));
        }
        for (prose, headers, buttons) in [
            (
                true,
                vec!["Строки и столбцы", "Выравнивание", "Данные"],
                vec![
                    "Строка выше",
                    "Строка ниже",
                    "Столбец слева",
                    "Столбец справа",
                    "Удалить ▾",
                    "По левому краю",
                    "По центру",
                    "По правому краю",
                    "Выровнять пробелами",
                ],
            ),
            (
                false,
                vec!["Строки", "Переход"],
                vec!["Строку вверх", "Строку вниз", "Последняя правка"],
            ),
        ] {
            s = RibbonState::new(
                Ru,
                Full,
                &Editor(Ru, prose, false),
                CaretContext {
                    line: 1,
                    ..Default::default()
                },
                &WorkspaceActionBundle::build(),
            );
            if prose {
                s.active_tab = s.tabs.len() - 1;
            }
            s.focus = RibbonFocus::TabBody { item_idx: 0 };
            view.draw(&mut s, &mut buf);
            let body = row(&buf, 1) + &row(&buf, 2);
            for label in headers {
                assert!(row(&buf, 3).contains(label), "{label}: {body}");
            }
            for label in buttons {
                assert!(body.contains(label), "{label}: {body}");
            }
        }
    }
}
#[test]
fn t0_ascii_chrome_on_every_tab_and_visible_font_at_64() {
    let theme = Theme::new(PaletteName::RosePine, Tier::T0);
    let glyphs = ChromeGlyphs::for_config(Tier::T0, IconSet::Full, false);
    let bundle = WorkspaceActionBundle::build();
    for (prose, line) in [(true, 1), (true, 2), (true, 3), (false, 0)] {
        let mut s = RibbonState::new(
            Ru,
            Full,
            &Editor(Ru, prose, true),
            CaretContext {
                line,
                ..Default::default()
            },
            &bundle,
        );
        s.toggles = RibbonToggleState {
            is_dirty: true,
            size_locked: true,
            pressed_actions: vec![
                "style.normal".into(),
                "mode.live".into(),
                "toggle.marks".into(),
            ],
            active_lang: "Rust".into(),
            text_width: 78,
            clamped_width: Some(68),
        };
        for w in [64, 120, 240] {
            let h = if w == 64 { 24 } else { 36 };
            let p = plan(h, Full, RulerMode::Off, 0, 0, false, false);
            let area = Rect::new(0, 0, w, h);
            let mut buf = Buffer::empty(area);
            let view = fixture(area, &p, &theme, &glyphs, Ru, KeyTipsMode::OnEntry);
            for i in 0..s.tabs.len() {
                s.active_tab = i;
                view.draw(&mut s, &mut buf);
                let body = buf
                    .content
                    .iter()
                    .skip(w as usize)
                    .map(|c| c.symbol())
                    .collect::<String>();
                for cell in &buf.content {
                    assert!(
                        cell.symbol()
                            .chars()
                            .all(|c| matches!(c,' '..='~'|'А'..='я'|'ё'|'Ё')),
                        "{}: {body}",
                        cell.symbol()
                    );
                }
                match (s.tab().physical(), w) {
                    (Some('H'), 64) => {
                        for c in ["Ж", "К", "З"] {
                            assert!(body.contains(c), "{body}");
                        }
                    }
                    (Some('H'), 120) => {
                        assert!(body.contains("[Обычный]") && body.contains("[$]"), "{body}")
                    }
                    (Some('K'), 120) => assert!(body.contains("Rust v")),
                    (Some('L'), 240) => {
                        assert!(body.contains("< 78 (68) >") && body.contains("[=]"))
                    }
                    (Some('W'), 240) if prose => assert!(body.contains("[Живой]")),
                    _ => {}
                }
            }
        }
    }
}

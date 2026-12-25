#![deny(unsafe_code)]
use super::*;
use ratatui_core::style::Modifier;
fn paint(s: &mut RibbonState, w: u16, tier: Tier, lang: UiLang, tips: KeyTipsMode) -> Buffer {
    let h = if w <= 80 { 24 } else { 36 };
    let p = plan(h, Full, RulerMode::Off, 0, 0, false, false);
    let theme = Theme::new(PaletteName::RosePine, tier);
    let g = ChromeGlyphs::for_config(tier, IconSet::Full, false);
    let a = Rect::new(0, 0, w, h);
    let mut b = Buffer::empty(a);
    fixture(a, &p, &theme, &g, lang, tips).draw(s, &mut b);
    b
}
fn row(b: &Buffer, y: u16) -> String {
    (0..b.area.width).map(|x| b[(x, y)].symbol()).collect()
}
fn tab(s: &mut RibbonState, key: char) {
    s.active_tab = s
        .tabs
        .iter()
        .position(|t| t.physical() == Some(key))
        .unwrap();
}
#[test]
fn exact_keytip_rows_and_stationary_buttons() {
    for tips in [KeyTipsMode::Tabs, KeyTipsMode::Always] {
        for (key, expected) in [
            ('H', "1Ж 2К 4З"),
            ('N', "СБлок кода ЙЦитата"),
            ('L', "ЬПоля ▾"),
            ('W', "ФНазад ВВперёд"),
        ] {
            let mut s = state();
            tab(&mut s, key);
            let b = paint(&mut s, 120, Tier::T3, Ru, tips);
            let hits = s.hits.clone();
            press(&mut s, F(9));
            press(&mut s, Enter);
            let after = paint(&mut s, 120, Tier::T3, Ru, tips);
            assert_eq!(hits, s.hits);
            let body = row(&after, 1) + &row(&after, 2);
            assert!(body.contains(expected), "{body}");
            if key == 'H' {
                for text in [
                    "МВставить ЧВырезать │ 1Ж",
                    "│ Г•▾ Т№▾",
                    "Ф⇤ Ш⇥",
                    "Обычный Заголовок 1 Заголовок 2",
                ] {
                    assert!(body.contains(text), "{body}");
                }
            }
            for y in 1..=2 {
                let mut expected = row(&after, y).chars().collect::<Vec<_>>();
                for (r, hit) in &hits {
                    if r.y == y && matches!(hit, RibbonHit::Item(_)) && tips != KeyTipsMode::Always
                    {
                        expected[r.x as usize] = ' ';
                    }
                }
                assert_eq!(row(&b, y), expected.into_iter().collect::<String>());
            }
        }
    }
}
#[test]
fn compact_priority_and_find_arrow() {
    for (w, tier, lang) in [
        (64, Tier::T3, Ru),
        (64, Tier::T3, En),
        (80, Tier::T0, Ru),
        (80, Tier::T3, Ru),
    ] {
        let mut s = state();
        s.refresh(lang, &Editor(lang, true, false), Default::default());
        let b = paint(&mut s, w, tier, lang, KeyTipsMode::Tabs);
        let text = row(&b, 1);
        assert!(
            text.contains(if tier == Tier::T0 {
                "-v  1.v"
            } else {
                "•▾  №▾"
            }),
            "{text}"
        );
        assert!(
            text.contains(if tier == Tier::T0 {
                "<|  |>"
            } else {
                "⇤  ⇥"
            }),
            "{text}"
        );
        assert!(!text.contains("Вставить"));
        if w == 80 {
            assert!(
                text.contains(if tier == Tier::T0 {
                    "Найти  v  Заменить"
                } else {
                    "⌕ Найти ▾  Заменить"
                }),
                "{text}"
            );
        }
    }
}
#[test]
fn context_badges_and_pairs() {
    for (line, label) in [(1, "Таблица"), (2, "Блок кода"), (3, "Ссылка")] {
        let mut s = state();
        s.refresh(
            Ru,
            &Editor(Ru, true, false),
            CaretContext {
                line,
                ..Default::default()
            },
        );
        tab(&mut s, 'J');
        let b = paint(&mut s, 120, Tier::T1, Ru, KeyTipsMode::Tabs);
        assert!(
            row(&b, 0).contains(&format!("Ц Вид │ О {label}")),
            "{}",
            row(&b, 0)
        );
        assert!(b[(0, 0)].modifier.contains(Modifier::REVERSED));
        for (r, h) in &s.hits {
            if matches!(h, RibbonHit::Tab(_)) {
                assert!(b[(r.x + 1, 0)].modifier.contains(Modifier::REVERSED));
            }
        }
        if line == 1 {
            assert!(row(&b, 1).contains("Строка выше  Строка ниже"));
            assert!(row(&b, 2).contains("Столбец слева  Столбец справа"));
            s.focus = RibbonFocus::TabBody { item_idx: 0 };
            assert!(
                s.status_hint(Ru, false, false)
                    .unwrap()
                    .starts_with("Вставить строку выше")
            );
        }
    }
}
#[test]
fn gallery_colors_padding_and_strike() {
    use crate::commands::tree::tui::theme::Role;
    for tier in [Tier::T1, Tier::T2, Tier::T3] {
        let t = Theme::new(PaletteName::RosePine, tier);
        let mut s = state();
        s.toggles.pressed_actions = vec!["style.normal".into(), "toggle.marks".into()];
        let b = paint(&mut s, 120, tier, Ru, KeyTipsMode::Tabs);
        for (r, h) in &s.hits {
            let cell = &b[(r.x + 1, r.y)];
            match h {
                RibbonHit::Style(k) => {
                    assert_eq!(
                        cell.fg,
                        match k {
                            1 | 2 => t.color(Role::Accent),
                            4 => t.color(Role::Subtext),
                            _ => t.editor_text_fg(),
                        }
                    );
                    assert_eq!(cell.modifier.contains(Modifier::BOLD), *k != 0);
                    assert!(!cell.modifier.contains(Modifier::UNDERLINED));
                }
                RibbonHit::Item(i)
                    if s.tab().items().nth(*i).unwrap().action.ends_with("/strike") =>
                {
                    assert!(cell.modifier.contains(Modifier::CROSSED_OUT))
                }
                _ => {}
            }
            if tier == Tier::T3
                && matches!(cell.symbol(), "О" | "¶")
                && cell.bg != t.ribbon_body().bg.unwrap_or_default()
            {
                assert_eq!(cell.bg, b[(r.x, r.y)].bg);
                assert_eq!(cell.bg, b[(r.right(), r.y)].bg);
            }
        }
    }
}
#[test]
fn disabled_commands_lock_hint_and_margins() {
    let mut s = state();
    s.toggles.in_code_injection = true;
    s.toggles.size_locked = true;
    s.refresh(Ru, &Editor(Ru, true, false), Default::default());
    for (key, reason, n) in [
        ('H', "Внутри блока кода разметка Markdown не действует", 16),
        (
            'L',
            "Размеры листа закреплены — Ctrl+L или Макет → Замок",
            3,
        ),
    ] {
        tab(&mut s, key);
        let disabled = s
            .tab()
            .items()
            .enumerate()
            .filter(|(_, c)| c.disabled_reason.as_deref() == Some(reason))
            .map(|(i, _)| i)
            .collect::<Vec<_>>();
        assert_eq!(disabled.len(), n);
        for item_idx in disabled {
            s.focus = RibbonFocus::TabBody { item_idx };
            assert_eq!(s.status_hint(Ru, false, false).unwrap(), reason);
            assert_eq!(press(&mut s, Enter), RibbonEvent::Consumed);
            assert_eq!(s.focus, RibbonFocus::TabBody { item_idx });
        }
    }
    let item_idx = s
        .tab()
        .items()
        .position(|c| c.action.ends_with("toggle.lock"))
        .unwrap();
    s.focus = RibbonFocus::TabBody { item_idx };
    assert_eq!(
        s.status_hint(Ru, false, false).unwrap(),
        "Замок размеров: закрыт · Ctrl+L · путь: F9 Д Д · Enter: открыть · Esc: назад"
    );
    s.toggles.size_locked = false;
    s.refresh(Ru, &Editor(Ru, true, false), Default::default());
    assert!(
        s.status_hint(Ru, false, false)
            .unwrap()
            .contains("Enter: закрыть")
    );
    press(&mut s, Char('m'));
    let b = paint(&mut s, 120, Tier::T3, Ru, KeyTipsMode::Tabs);
    let text = b.content.iter().map(|c| c.symbol()).collect::<String>();
    assert_eq!(text.matches("Компактный вид").count(), 1);
    for name in [
        "Обычные 4/4/1/1",
        "Узкие 2/2/1/1",
        "Широкие 8/8/1/1",
        "Настраиваемые поля…",
    ] {
        assert!(text.contains(name));
    }
    assert_eq!(
        press(&mut s, Char('4')),
        RibbonEvent::Invoke(
            ActionAddr::parse("action://vibe.editor.shell/margins.dialog").unwrap()
        )
    );
}

fn index(s: &RibbonState, action: &str) -> usize {
    s.tab()
        .items()
        .position(|c| c.action.ends_with(action))
        .unwrap()
}
fn rect(s: &RibbonState, hit: RibbonHit) -> Rect {
    s.hits.iter().find(|(_, h)| *h == hit).unwrap().0
}
#[test]
fn focused_ribbon_item_is_always_visible() {
    let mut s = state();
    tab(&mut s, 'L');
    s.toggles.size_locked = true;
    assert!(row(&paint(&mut s, 80, Tier::T3, Ru, KeyTipsMode::Tabs), 1).contains("◆ Замок"));
    for prose in [true, false] {
        s.refresh(Ru, &Editor(Ru, prose, false), Default::default());
        for t in 1..s.tabs.len() {
            s.active_tab = t;
            for item_idx in 0..s.tab().items().count() {
                s.focus = RibbonFocus::TabBody { item_idx };
                for width in [64, 80] {
                    let b = paint(&mut s, width, Tier::T3, Ru, KeyTipsMode::Tabs);
                    assert!(
                        s.hits
                            .iter()
                            .any(|(r, h)| *h == RibbonHit::Item(item_idx) && r.width > 1),
                        "{item_idx}: {}",
                        row(&b, 1)
                    );
                }
            }
        }
    }
}
#[test]
fn code_groups_match_across_languages() {
    for lang in [Ru, En] {
        let mut s = state();
        s.refresh(lang, &Editor(lang, false, false), Default::default());
        tab(&mut s, 'K');
        s.toggles.active_lang = "Rust".into();
        let b = paint(&mut s, 80, Tier::T3, lang, KeyTipsMode::Tabs);
        let mut i = 0;
        let names = s
            .tab()
            .groups
            .iter()
            .filter_map(|group| {
                let visible = s.hits.iter().any(|(_, h)| *h == RibbonHit::Item(i));
                i += group.commands.len();
                visible.then(|| group.commands[0].action.rsplit('/').next().unwrap())
            })
            .collect::<Vec<_>>();
        assert_eq!(
            names,
            ["duplicate.line", "find", "syntax.language"],
            "{}",
            row(&b, 1)
        );
        assert!(row(&b, 1).contains("Rust ▾"));
    }
}
#[test]
fn menus_follow_button_and_mark_current_value() {
    for (tier, marker) in [(Tier::T3, "•"), (Tier::T0, "*")] {
        let mut s = state();
        tab(&mut s, 'L');
        s.toggles.text_width = 78;
        s.toggles.pressed_actions.push("margins.narrow".into());
        for (action, value) in [("margins.menu", "Узкие"), ("width.focus", "78")] {
            let item_idx = index(&s, action);
            s.focus = RibbonFocus::Inactive;
            let before = paint(&mut s, 120, tier, Ru, KeyTipsMode::Tabs);
            let button = rect(&s, RibbonHit::Item(item_idx));
            s.focus = RibbonFocus::Dropdown {
                item_idx,
                sub_idx: 0,
            };
            let b = paint(&mut s, 120, tier, Ru, KeyTipsMode::Tabs);
            let menu = rect(&s, RibbonHit::Sub(1));
            assert_eq!(menu.x, button.x);
            assert!(row(&b, menu.y).contains(&format!("{marker} {value}")));
            let other = if action == "margins.menu" {
                "Обычные"
            } else {
                "66"
            };
            for (y, label) in [(menu.y - 1, other), (menu.y, value)] {
                assert!(
                    row(&b, y)
                        .chars()
                        .skip(usize::from(menu.x + 4))
                        .collect::<String>()
                        .starts_with(label)
                );
            }
            let pos = (button.x + 1, button.y);
            assert_ne!(before[pos].style(), b[pos].style());
        }
    }
}
#[test]
fn full_labels_and_compact_styles() {
    for (tier, icons) in [(Tier::T0, IconSet::Full), (Tier::T3, IconSet::Simple)] {
        let mut s = state();
        s.toggles.pressed_actions = vec!["style.normal".into(), "toggle.marks".into()];
        let p = plan(36, Full, RulerMode::Off, 0, 0, false, false);
        let t = Theme::new(PaletteName::RosePine, tier);
        let g = ChromeGlyphs::for_config(tier, icons, false);
        let a = Rect::new(0, 0, 120, 36);
        let mut b = Buffer::empty(a);
        fixture(a, &p, &t, &g, Ru, KeyTipsMode::Tabs).draw(&mut s, &mut b);
        let text = row(&b, 1) + &row(&b, 2);
        for label in ["Очистить", "Цитата", "Линия"] {
            assert!(text.contains(label), "{text}");
        }
    }
    for (lang, title) in [(Ru, "Стили"), (En, "Styles")] {
        let mut s = state();
        s.refresh(lang, &Editor(lang, true, false), Default::default());
        for (tier, arrow) in [(Tier::T3, "▾"), (Tier::T0, "v")] {
            let text = row(&paint(&mut s, 64, tier, lang, KeyTipsMode::Tabs), 1);
            assert!(text.contains(&format!("{title} {arrow}")), "{text}");
        }
    }
}
#[test]
fn gallery_pressed_is_reversed_on_t1() {
    let mut s = state();
    s.toggles.pressed_actions.push("one".into());
    let b = paint(&mut s, 120, Tier::T1, Ru, KeyTipsMode::Tabs);
    for k in 0..5 {
        let r = rect(&s, RibbonHit::Style(k));
        assert_eq!(
            b[(r.x + 1, r.y)].modifier.contains(Modifier::REVERSED),
            k == 1
        );
    }
}
#[test]
fn hints_describe_commands_and_live_state() {
    let mut s = state();
    for (key, action, expected) in [
        ('H', "bold", "Жирный: **текст** вокруг выделения"),
        (
            'N',
            "insert.table",
            "Вставить таблицу: новая таблица Markdown",
        ),
        ('N', "link", "Ссылка: вставить или изменить ссылку"),
        ('N', "insert.codeblock", "Блок кода: ограждённый блок кода"),
    ] {
        tab(&mut s, key);
        s.focus = RibbonFocus::TabBody {
            item_idx: index(&s, action),
        };
        let hint = s.status_hint(Ru, false, false).unwrap();
        assert!(
            hint.starts_with(expected) && hint.contains("путь: F9"),
            "{hint}"
        );
    }
    s.refresh(Ru, &Editor(Ru, false, false), Default::default());
    tab(&mut s, 'W');
    s.focus = RibbonFocus::TabBody {
        item_idx: index(&s, "toggle.line.numbers"),
    };
    for (ru, en) in [("выключены", "off"), ("включены", "on")] {
        assert!(
            s.status_hint(Ru, false, false)
                .unwrap()
                .starts_with(&format!("Номера строк: {ru}"))
        );
        assert!(
            s.status_hint(En, false, false)
                .unwrap()
                .starts_with(&format!("Line numbers: {en}"))
        );
        s.toggles.pressed_actions.push("toggle.line.numbers".into());
    }
}
#[test]
fn injection_preserves_clipboard_and_editing() {
    let mut s = state();
    s.toggles.in_code_injection = true;
    s.refresh(En, &Editor(En, true, false), Default::default());
    for key in ['H', 'N'] {
        tab(&mut s, key);
        for item_idx in 0..s.tab().items().count() {
            let c = s.tab().items().nth(item_idx).unwrap();
            let active = matches!(
                c.action.rsplit('/').next().unwrap(),
                "paste"
                    | "copy.with.context"
                    | "paste.plain"
                    | "preview.quote_selection"
                    | "cut"
                    | "copy"
                    | "undo"
                    | "redo"
                    | "find"
                    | "replace"
                    | "goto"
                    | "toggle.marks"
                    | "insert.symbol"
                    | "insert.date"
            );
            assert_eq!(c.disabled_reason.is_none(), active, "{}", c.action);
            if !active {
                s.focus = RibbonFocus::TabBody { item_idx };
                assert_eq!(
                    s.status_hint(En, false, false).unwrap(),
                    "Markdown formatting is disabled inside a code block"
                );
            }
        }
    }
}

#[test]
fn single_row_find_arrow_reserves_mono_bracket_at_custom_width() {
    for (tier, arrow) in [(Tier::T0, "v"), (Tier::T3, "▾")] {
        let mut s = state();
        let p = plan(24, Full, RulerMode::Off, 0, 0, false, false);
        let t = Theme::new(PaletteName::RosePine, tier);
        let g = ChromeGlyphs::for_config(tier, IconSet::Full, false);
        let a = Rect::new(0, 0, 120, 24);
        let mut b = Buffer::empty(a);
        fixture(a, &p, &t, &g, Ru, KeyTipsMode::Tabs).draw(&mut s, &mut b);
        let text = row(&b, 1);
        let gap = if tier == Tier::T0 { "  " } else { " " };
        assert!(
            text.contains(&format!("Найти{gap}{arrow}  Заменить")),
            "{text}"
        );
    }
}

#[test]
fn mono_focus_separates_tip_from_stationary_label() {
    let mut s = state();
    paint(&mut s, 120, Tier::T0, Ru, KeyTipsMode::Tabs);
    let hits = s.hits.clone();
    press(&mut s, F(9));
    press(&mut s, Enter);
    let b = paint(&mut s, 120, Tier::T0, Ru, KeyTipsMode::Tabs);
    for (rect, hit) in hits {
        if hit != RibbonHit::Item(0) {
            assert!(s.hits.contains(&(rect, hit)));
        }
    }
    assert!(row(&b, 1).contains("М[Вставить]"), "{}", row(&b, 1));
    let r = rect(&s, RibbonHit::Item(0));
    for x in r.x..r.right() {
        assert_eq!(b[(x, r.y)].modifier.contains(Modifier::REVERSED), x == r.x);
    }
}

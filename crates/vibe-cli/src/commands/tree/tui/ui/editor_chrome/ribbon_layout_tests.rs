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
fn all_commands_modal_renders_populated_list_and_status_hint() {
    for direct in [true, false] {
        let mut bundle = WorkspaceActionBundle::build();
        if direct {
            bundle.order.clear();
        }
        let mut s = RibbonState::new(
            Ru,
            Full,
            &Editor(Ru, true, false),
            Default::default(),
            &bundle,
        );
        if direct {
            s.focus = RibbonFocus::AllCommands;
        } else {
            press(&mut s, F(9));
            press(&mut s, F(9));
        }
        let b = paint(&mut s, 120, Tier::T3, Ru, KeyTipsMode::Tabs);
        let hint = s.status_hint(Ru, false, false).unwrap();
        assert!(
            hint.contains("путь: F9 ") && hint.matches(" · ").count() >= 2,
            "{hint}"
        );
        assert!(s.hits.len() > 10);
        let first = s.hits[0].0;
        assert_eq!(s.hits[0].1, RibbonHit::Sub(0));
        assert!(row(&b, first.y - 1).contains("Найти команду"));
        assert!(row(&b, first.y).contains(s.all.entry(&s.catalog).unwrap().label(Ru)));
        assert!(row(&b, first.y + 1).contains("F9"));
        assert!(
            (first.x..first.right())
                .any(|x| b[(x, first.y)].style() != b[(x, first.y + 1)].style())
        );
    }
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
                    "⌕ Найти  ▾  Заменить"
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
        ('H', "Внутри блока кода действуют правила кода", 8),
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
        "Замок размеров закрыт · Ctrl+L · путь: F9 Д Д · Enter: открыть · Esc: назад"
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

#![deny(unsafe_code)]
use super::*;

#[test]
fn sheet_grid_modes() {
    for tier in [Tier::T3, Tier::T0] {
        for (mode, zen) in [
            (Live, false),
            (Live, true),
            (Reading, false),
            (Split, false),
        ] {
            let mut e = editor("| H | Two |\n| --- | --- |\n| long | b |\n| x | c |");
            e.cursor_row = 3;
            e.mode = mode;
            e.zen = zen;
            e.page.prefs.special = SpecialChars::Off;
            let b = draw(&mut e, 160, 24, tier);
            let pane = if mode == Split { 80 } else { 0 };
            let text = (0..24)
                .map(|y| (pane..160).map(|x| b[(x, y)].symbol()).collect::<String>())
                .collect::<Vec<_>>();
            let expected = if tier == Tier::T0 {
                [
                    "+------+-----+",
                    "| H    | Two |",
                    "+------+-----+",
                    "| long | b   |",
                    "| x    | c   |",
                    "+------+-----+",
                ]
            } else {
                [
                    "┌──────┬─────┐",
                    "│ H    │ Two │",
                    "├──────┼─────┤",
                    "│ long │ b   │",
                    "│ x    │ c   │",
                    "└──────┴─────┘",
                ]
            };
            let y = text
                .iter()
                .position(|s| s.contains(expected[0]))
                .unwrap_or_else(|| panic!("{text:?}"));
            for (i, s) in expected.iter().enumerate() {
                let needle = if mode == Live && i == 4 {
                    "| x | c |"
                } else {
                    *s
                };
                assert!(text[y + i].contains(needle), "{text:?}");
            }
            let x = (pane..160)
                .find(|&x| b[(x, y as u16 + 1)].symbol() == "H")
                .unwrap();
            assert!(b[(x, y as u16 + 1)].modifier.contains(Modifier::BOLD));
        }
    }
}

#[test]
fn spacing_rows_stay_empty_with_all_marks() {
    for tier in [Tier::T3, Tier::T0] {
        for mode in [Live, Reading] {
            let mut e = editor("first\n\n\n# second\nthird");
            e.mode = mode;
            e.zen = true;
            e.page.prefs.special = SpecialChars::All;
            e.page.prefs.paragraph_spacing = 1;
            let b = draw(&mut e, 80, 24, tier);
            assert!(row(&b, 1).contains(if tier == Tier::T0 { '$' } else { '¶' }));
            for y in [2, 4] {
                assert!(row(&b, y).trim().is_empty(), "{}", screen(&b));
            }
            assert!(row(&b, 5).contains("third"));
        }
    }
}

#[test]
fn trailing_warning_is_edit_only() {
    let t = Theme::new(PaletteName::Midnight, Tier::T3);
    for (mode, zen) in [
        (Live, false),
        (Source, false),
        (Live, true),
        (Reading, false),
    ] {
        let mut e = editor("a  \nb   ");
        e.mode = mode;
        e.zen = zen;
        e.page.prefs.special = SpecialChars::Important;
        let b = draw(&mut e, 80, 24, Tier::T3);
        for (c, warn) in [("a", false), ("b", !zen && mode != Reading)] {
            let (x, y) = (0..24)
                .flat_map(|y| (0..80).map(move |x| (x, y)))
                .find(|&(x, y)| b[(x, y)].symbol() == c && y >= if zen { 1 } else { 3 })
                .unwrap();
            assert_eq!(
                Some(b[(x + 1, y)].bg) == t.trailing_space_style().bg,
                warn,
                "{mode:?} {zen} {c}"
            );
        }
    }
}

#[test]
fn heading_ink_and_fence_tag() {
    let t = Theme::new(PaletteName::Midnight, Tier::T3);
    let mut e = editor("# One\n## Two\n### Three\n```rust\nlet a = 1;\n```");
    e.mode = Reading;
    e.zen = true;
    e.page.prefs.special = SpecialChars::Off;
    let b = draw(&mut e, 80, 24, Tier::T3);
    let x = row(&b, 1).find("One").unwrap() as u16;
    for y in [1, 3, 5] {
        let c = &b[(x, y)];
        assert!(c.modifier.contains(Modifier::BOLD));
        assert!(!c.modifier.contains(Modifier::UNDERLINED));
    }
    assert_eq!(b[(x, 5)].fg, t.editor_text_fg());
    assert!(
        row(&b, 7).contains("let a = 1;") && row(&b, 7).trim_end().ends_with("rust"),
        "{}",
        screen(&b)
    );
    assert_eq!(
        Some(b[(x + e.viewport_width.cells - 1, 7)].fg),
        t.page_mark().fg
    );
    let mut e = editor(&format!("```rust\n{}\n```", "x".repeat(70)));
    e.mode = Reading;
    let b = draw(&mut e, 80, 24, Tier::T3);
    assert!(row(&b, 3).trim_end().ends_with("rust"));
    assert!(row(&b, 4).contains("xxx"));
}

#[test]
fn scrollbar_follows_content() {
    for tier in [Tier::T3, Tier::T0] {
        let mut e = editor(&"a\n".repeat(60));
        e.zen = true;
        let thumb = if tier == Tier::T0 { "#" } else { "┃" };
        let b = draw(&mut e, 120, 24, tier);
        assert!(row(&b, 1).contains(thumb));
        e.cursor_row = 59;
        let b = draw(&mut e, 120, 24, tier);
        assert!(!row(&b, 1).contains(thumb));
        assert!(row(&b, 22).contains(thumb));
    }
}

#[test]
fn ribbon_flags_follow_source() {
    let mut e = editor("### **bold _word_**\n> - [x] ~~abc~~\n- __abc__\n1. ||abc||\n`abc`");
    for (n, col) in [13, 11, 5, 6, 2].into_iter().enumerate() {
        e.cursor_row = n;
        e.cursor_col = col;
        let f: MarkdownActiveFlags = e.active_formatting_flags();
        assert!(match n {
            0 => f.heading_level == 3 && f.bold && f.italic,
            1 => f.quote && f.task_list && f.strike,
            2 => f.bullet_list && f.underline,
            3 => f.numbered_list && f.spoiler,
            _ => f.code,
        });
    }
    assert!(!e.is_dirty());
    e.insert("a");
    assert!(e.is_dirty());
}

#[test]
fn wide_grid_scroll_and_fence_navigation() {
    let mut e = editor(&format!(
        "| H | Last |\n| --- | --- |\n| {} | z |",
        "x".repeat(100)
    ));
    e.cursor_row = 2;
    e.page.prefs.soft_wrap = true;
    press(&mut e, K::End, M::NONE);
    let b = draw(&mut e, 80, 24, Tier::T3);
    assert!(e.page.left > 0 && screen(&b).contains("z |"));
    e.set_mode(Reading);
    e.page.left = 0;
    for _ in 0..30 {
        press(&mut e, K::Right, M::NONE);
    }
    let b = draw(&mut e, 80, 24, Tier::T3);
    assert!(screen(&b).contains("Last │"));
    let mut e = editor("```rust\nlet a = 1;\n```");
    e.cursor_row = 1;
    draw(&mut e, 80, 24, Tier::T3);
    press(&mut e, K::Up, M::NONE);
    assert_eq!(e.cursor_row, 0);
    assert!(screen(&draw(&mut e, 80, 24, Tier::T3)).contains("```rust"));
}

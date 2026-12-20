#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::{
    settings::page_prefs::HeadingRhythm,
    ui::editor_chrome::{contribution::RulerMarkerKind, stats_modal::DocumentStats},
};

#[test]
fn injected_code_is_not_prose() {
    let mut e = editor("two words\n~~~rs\n    - x  \n\n\n    next\n~~~\n```json\n{}\n```");
    e.cursor_row = 2;
    e.page.prefs.special = SpecialChars::All;
    assert_eq!(e.active_injection_lang().as_deref(), Some("Rust"));
    assert_eq!(e.injection_at_caret().unwrap().lines, 2..6);
    assert_eq!(e.injections()[1].language, "JSON");
    let markers = e.injection_ruler_markers().unwrap();
    assert_eq!(markers.len(), 1);
    assert_eq!(markers[0].kind, RulerMarkerKind::Indent);
    assert_eq!(e.fenced_code_lines(), 5);
    let mut stats = DocumentStats::compute(&e.value(), None);
    e.apply_prose_stats(&mut stats);
    assert_eq!(stats.words, 2);
    let t = Theme::new(PaletteName::Midnight, Tier::T3);
    let lines = e.page_lines(Live, 50, &t, 0..e.line_count());
    let code: Vec<_> = lines
        .iter()
        .filter(|l| (2..6).contains(&l.source))
        .collect();
    assert_eq!(code.len(), 4);
    assert!(code.iter().all(|l| l.code && !l.virtual_gap));
    assert!(!code[0].units.iter().any(|u| u.text == "↵"));
    e.cursor_row = 1;
    e.cursor_col = 5;
    e.insert("t");
    e.cursor_row = 2;
    assert_eq!(e.active_injection_lang().as_deref(), Some("Plain"));
}

#[test]
fn first_line_indent_and_heading_rhythm() {
    let mut e = editor("one\n\ntwo\n# title\nthree\n\nfour");
    let t = Theme::new(PaletteName::Midnight, Tier::T3);
    for mode in [Live, Reading] {
        e.page.prefs.paragraph_spacing = 0;
        let lines = e.page_lines(mode, 40, &t, 0..e.line_count());
        assert_eq!(
            lines.iter().map(|l| l.inset).collect::<Vec<_>>(),
            [0, 2, 0, 0, 2]
        );
        for (height, rhythm, expected) in [
            (23, HeadingRhythm::ByLevel, 2),
            (24, HeadingRhythm::Even, 2),
            (24, HeadingRhythm::ByLevel, 3),
        ] {
            e.set_viewport(40, height);
            e.page.prefs.heading_rhythm = rhythm;
            e.page.prefs.paragraph_spacing = 2;
            let lines = e.page_lines(mode, 40, &t, 0..e.line_count());
            assert_eq!(
                lines
                    .iter()
                    .filter(|l| l.source == 3 && l.virtual_gap)
                    .count(),
                expected
            );
            assert_eq!(
                lines
                    .iter()
                    .filter(|l| l.source == 4 && l.virtual_gap)
                    .count(),
                2
            );
        }
        e.page.prefs.heading_rhythm = HeadingRhythm::Even;
    }
}

#[test]
fn properties_fold_but_remain_editable() {
    let mut e = editor("---\ntitle: hello\ntags: test\n---\nbody words");
    assert_eq!(e.prose_word_count(), 2);
    let t = Theme::new(PaletteName::Midnight, Tier::T3);
    let source = e.page_lines(Source, 50, &t, 0..e.line_count());
    assert!(
        source[1].units[0]
            .style
            .add_modifier
            .contains(Modifier::DIM)
    );
    e.mode = Reading;
    assert!(screen(&draw(&mut e, 80, 24, Tier::T3)).contains("▸ Properties: title, tags"));
    e.mode = Live;
    assert!(screen(&draw(&mut e, 80, 24, Tier::T3)).contains("title: hello"));
    e.cursor_row = 4;
    assert!(screen(&draw(&mut e, 80, 24, Tier::T0)).contains("> Properties: title, tags"));
}

#[test]
fn code_frame_edges_and_wrap() {
    let mut e = editor("```rs\n    - item\n```");
    e.mode = Reading;
    for (tier, edges) in [(Tier::T1, "╭╮╰╯│"), (Tier::T0, "+-|")] {
        let text = screen(&draw(&mut e, 80, 24, tier));
        assert!(edges.chars().all(|c| text.contains(c)), "{text}");
    }
    let b = draw(&mut e, 80, 24, Tier::T3);
    let y = (0..24).find(|&y| row(&b, y).contains("item")).unwrap();
    let x = row(&b, y).find("- item").unwrap() as u16;
    let t = Theme::new(PaletteName::Midnight, Tier::T3);
    assert_eq!(Some(b[(x - 5, y)].bg), t.code().bg);
    assert_eq!(Some(b[(x - 6, y)].bg), t.page().bg);
}

#[test]
fn reading_scrolls_the_visible_grid_only() {
    let mut e = editor(&format!(
        "| A | B |\n|---|---|\n| {} | END |\n{}",
        "x".repeat(120),
        "\n# text\n".repeat(40)
    ));
    e.set_mode(Reading);
    let initial = screen(&draw(&mut e, 80, 24, Tier::T3));
    assert!(initial.contains('›'), "{initial}");
    for _ in 0..50 {
        press(&mut e, K::Right, M::NONE);
    }
    let end = screen(&draw(&mut e, 80, 24, Tier::T3));
    assert!(end.contains('‹') && end.contains("END"), "{end}");
    e.preview_scroll = 30;
    draw(&mut e, 80, 24, Tier::T3);
    e.preview_scroll = 0;
    assert_eq!(initial, screen(&draw(&mut e, 80, 24, Tier::T3)));
}

#[test]
fn code_continuation_keeps_indent_not_list_prefix() {
    let mut e = editor(&format!("~~~rust\n    - {}\n~~~", "xx ".repeat(50)));
    e.set_mode(Reading);
    e.page.prefs.soft_wrap = true;
    let b = draw(&mut e, 80, 24, Tier::T3);
    let first = (0..23).find(|&y| row(&b, y).contains("- x")).unwrap();
    let position = |y| row(&b, y).chars().position(|c| matches!(c, '-' | 'x'));
    assert_eq!(position(first), position(first + 1));
}

#![deny(unsafe_code)]
use super::*;
use crate::commands::{
    tree::tui::{
        settings::page_prefs::{PagePrefs, SpecialChars},
        theme::{PaletteName, Theme, Tier},
        ui::editor_chrome::doc_store::DocStore,
    },
    workspace_tui::tui_store::TuiStoreLayout,
};
use KeyCode as K;
use KeyModifiers as M;
use PreviewMode::*;
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier},
};
use ratatui_crossterm::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
fn editor(text: &str) -> MarkdownEditor {
    let mut e = MarkdownEditor::new(text, "doc", UiLang::En);
    e.width_mode = EditorWidthMode::CenteredColumn;
    e.column_width = 78;
    e.set_page(&PagePrefs::default(), None, None);
    e
}
fn draw(e: &mut MarkdownEditor, w: u16, h: u16, tier: Tier) -> Buffer {
    let a = Rect::new(0, 0, w, h);
    let mut b = Buffer::empty(a);
    e.render(a, &mut b, &Theme::new(PaletteName::Midnight, tier));
    b
}
fn row(b: &Buffer, y: u16) -> String {
    (0..b.area.width).map(|x| b[(x, y)].symbol()).collect()
}
fn screen(b: &Buffer) -> String {
    (0..b.area.height)
        .map(|y| row(b, y))
        .collect::<Vec<_>>()
        .join("\n")
}
fn press(e: &mut MarkdownEditor, code: KeyCode, m: M) {
    e.handle_key(KeyEvent::new(code, m));
}
fn click(e: &mut MarkdownEditor, column: u16, row: u16) {
    e.handle_mouse(MouseEvent {
        column,
        row,
        kind: MouseEventKind::Down(MouseButton::Left),
        modifiers: M::NONE,
    });
}
#[test]
fn sheet_matrix_preserves_document_and_has_no_frames() {
    let mut e = editor("Слово — мир ·");
    for tier in [Tier::T3, Tier::T2, Tier::T1, Tier::T0] {
        for (w, h) in [(120, 36), (80, 24), (64, 24)] {
            for mode in [Live, Source, Reading, Split] {
                e.set_mode(mode);
                let b = draw(&mut e, w, h, tier);
                let text = screen(&b);
                assert!(text.contains("Слово — мир ·"), "{text}");
                assert!(
                    !text.contains([
                        '╔', '═', '╗', '║', '╚', '╝', '┌', '─', '┐', '│', '└', '┘', '╦', '╩'
                    ]),
                    "{text}"
                );
                if matches!(tier, Tier::T1 | Tier::T0) {
                    assert!(b.content.iter().all(|c| c.bg == Color::Reset));
                }
                if tier == Tier::T0 {
                    assert!(row(&b, 0).is_ascii());
                }
                if h == 24 {
                    assert!(row(&b, 2).trim().is_empty());
                    assert!(row(&b, 21).trim().is_empty());
                    assert!(row(&b, 3).contains("Слово"));
                }
            }
        }
    }
}
#[test]
fn fit_and_zen_preserve_padding_and_source_origin() {
    for w in [80, 120] {
        let mut e = editor("hello");
        press(&mut e, K::Char('u'), M::ALT);
        let b = draw(&mut e, w, 24, Tier::T3);
        assert_eq!(e.viewport_width.cells, w - 8);
        assert_eq!(b[(4, 3)].symbol(), "h");
        press(&mut e, K::F(3), M::NONE);
        let b = draw(&mut e, w, 24, Tier::T3);
        assert_eq!(b[(5, 3)].symbol(), "h");
        assert_eq!(b[(0, 3)].symbol(), " ");
        e.zen_view(true, Live, 0, 0);
        let b = draw(&mut e, w, 24, Tier::T3);
        assert_eq!(b[(4, 1)].symbol(), "h");
        assert!(row(&b, 0).trim().is_empty());
        assert_eq!(e.viewport_height, 22);
    }
}
#[test]
fn spacing_replaces_blank_runs_and_virtual_gaps_are_not_source() {
    for mode in [Live, Reading] {
        for (n, compact) in [(1, false), (0, false), (1, true)] {
            for text in ["a\n\nb", "a\n\n\n\nb", "# a\nb", "- a\n- b"] {
                let mut e = editor(text);
                e.mode = mode;
                e.page.prefs.paragraph_spacing = n;
                e.page.prefs.compact = compact;
                let lines = e.page_lines(mode, 40, &Theme::default(), 0..e.line_count());
                let gap = n == 1 && !compact && !text.starts_with('-');
                assert_eq!(lines.len(), 2 + usize::from(gap), "{mode:?} {text}");
                if gap {
                    assert_eq!(lines[1].virtual_gap, text.starts_with('#'));
                    assert_eq!(lines[1].source, 1);
                }
                if mode == Live {
                    draw(&mut e, 80, 24, Tier::T3);
                    press(&mut e, K::Down, M::NONE);
                    assert_eq!(e.cursor_row, if gap { 1 } else { e.line_count() - 1 });
                }
            }
        }
    }
    let mut e = editor("# a\nb");
    draw(&mut e, 80, 24, Tier::T3);
    press(&mut e, K::Down, M::SHIFT);
    press(&mut e, K::End, M::SHIFT);
    press(&mut e, K::Char('c'), M::CONTROL);
    assert_eq!(e.clipboard, "# a\nb");
    click(&mut e, 6, 4);
    assert_eq!(e.cursor_row, 1);
    let mut e = editor("a\n\n\nb");
    e.mode = Source;
    assert_eq!(e.page_lines(Source, 40, &Theme::default(), 0..4).len(), 4);
}
#[test]
fn scrolloff_click_freezes_then_key_resumes_and_pages_overlap() {
    let mut e = editor(&vec!["abc"; 80].join("\n"));
    draw(&mut e, 80, 24, Tier::T3);
    press(&mut e, K::PageDown, M::NONE);
    assert_eq!(e.cursor_row, 16);
    press(&mut e, K::PageUp, M::NONE);
    assert_eq!(e.cursor_row, 0);
    e.set_cursor_line(80);
    draw(&mut e, 80, 24, Tier::T3);
    assert_eq!(e.scroll_row, 65);
    click(&mut e, 6, 3);
    draw(&mut e, 80, 24, Tier::T3);
    assert_eq!(e.cursor_row, 65);
    assert_eq!(e.scroll_row, 65);
    press(&mut e, K::Down, M::NONE);
    draw(&mut e, 80, 24, Tier::T3);
    assert_eq!(e.scroll_row, 63);
}
#[test]
fn wrapping_and_horizontal_overflow() {
    let mut e = editor("Проверка русских слов без разрывов и пробелов перед концом строки");
    e.zen = true;
    e.width_mode = EditorWidthMode::FitToScreen;
    let b = draw(&mut e, 28, 24, Tier::T3);
    for word in e.value().split_whitespace() {
        assert!(screen(&b).contains(word));
    }
    for text in [
        "имя\u{a0}фамилия",
        "имя\u{202f}фамилия",
        "имя\u{2011}фамилия",
        "имя\u{2060}фамилия",
    ] {
        let s = format!("начало {text}");
        let (n, _) = visual_layout::page_break(&s, 12, false);
        assert_eq!(&s[..n], "начало ");
    }
    let s = "начало слова — конец";
    let (n, _) = visual_layout::page_break(s, 13, false);
    assert!(!s[n..].starts_with('—'));
    let s = "https://abc.org/path/to/page";
    let (n, _) = visual_layout::page_break(s, 18, false);
    assert!(s[..n].ends_with('/'));
    let mut e = editor("abcdefghijklmnop\u{ad}qrstuvwxyz");
    e.zen = true;
    e.width_mode = EditorWidthMode::FitToScreen;
    let b = draw(&mut e, 28, 24, Tier::T3);
    assert!(row(&b, 1).trim_end().ends_with('-'));
    assert!(!screen(&b).contains('\u{ad}'));
    for tier in [Tier::T3, Tier::T0] {
        for mode in [Live, Source] {
            let mut e = editor(&"z".repeat(180));
            e.mode = mode;
            press(&mut e, K::Char('z'), M::ALT);
            let b = draw(&mut e, 80, 24, tier);
            assert!(row(&b, 3).contains(if tier == Tier::T0 { '>' } else { '›' }));
            press(&mut e, K::End, M::NONE);
            let b = draw(&mut e, 80, 24, tier);
            assert!(row(&b, 3).contains(if tier == Tier::T0 { '<' } else { '‹' }));
        }
    }
}
#[test]
fn marks_and_warning_layers() {
    let mut e = editor("a  \nb\\\nc \nd   \ne  \n\nf\u{202e}g\u{200b}\u{ad}\nh  ");
    e.page.prefs.special = SpecialChars::Important;
    e.zen = true;
    let t = Theme::new(PaletteName::Midnight, Tier::T3);
    let b = draw(&mut e, 80, 24, Tier::T3);
    assert!(row(&b, 1).contains("a··↵"));
    assert!(row(&b, 2).contains("b\\↵"));
    assert_ne!(Some(b[(7, 1)].bg), t.trailing_space_style().bg);
    for y in [3, 4, 5, 8] {
        assert_ne!(Some(b[(7, y)].bg), t.trailing_space_style().bg);
    }
    assert_eq!(Some(b[(7, 7)].fg), t.bidi_warning_style().fg);
    assert!(row(&b, 7).contains("f⇄g¦¬"));
    let mut e = editor("a b\tc\u{a0}d\u{202e}e\u{1} ");
    e.page.prefs.special = SpecialChars::All;
    e.zen = true;
    let b = draw(&mut e, 80, 24, Tier::T0);
    let text = row(&b, 1);
    assert!(text.contains("a b") && text.contains("!e^A_$"), "{text}");
    assert!(!text.contains(['·', '→', '°']));
    for c in b
        .content
        .iter()
        .filter(|c| matches!(c.symbol(), "!" | "_" | "$" | "^"))
    {
        assert!(c.modifier.contains(Modifier::REVERSED));
    }
}
#[test]
fn reading_reflows_with_hanging_quotes_and_hard_breaks() {
    let mut e = editor(
        "> > first\n> > second third fourth fifth\n\n- list\n  continuation\n- next\n\nalpha  \nbeta",
    );
    e.zen = true;
    e.mode = Reading;
    e.page.prefs.soft_wrap = false;
    let b = draw(&mut e, 28, 24, Tier::T3);
    assert!(row(&b, 1).contains("▎ ▎ first second"));
    assert!(row(&b, 2).contains("▎ ▎ "));
    assert!(screen(&b).contains("list continuation"));
    assert!(!screen(&b).contains("alpha beta"));
}
#[test]
fn toggles_are_local_persistent_and_lock_is_quiet() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("doc.md");
    let layout = TuiStoreLayout::from_settings_dir(dir.path());
    let mut p = PagePrefs::default();
    let mut e = editor("text");
    e.set_page_with_layout(&p, Some(&path), &layout);
    press(&mut e, K::Char(']'), M::ALT);
    assert_eq!(e.column_width, 78);
    assert!(e.page.message.is_some());
    p.size_lock = false;
    e.update_page_prefs(&p);
    press(&mut e, K::Char('.'), M::ALT);
    press(&mut e, K::F(5), M::SHIFT);
    press(&mut e, K::F(8), M::SHIFT);
    e.update_page_prefs(&p);
    assert!(!e.page.prefs.soft_wrap);
    assert!(!e.is_dirty());
    let mut restored = editor("text");
    restored.set_page(&p, Some(&path), Some(&DocStore::load(&layout)));
    assert_eq!(restored.column_width, 82);
    assert!(!restored.page.prefs.soft_wrap);
    assert_eq!(restored.page.prefs.special, SpecialChars::Important);
}

#[test]
fn large_document_click_preserves_wrapped_anchor() {
    let mut e = editor(&format!(
        "{}\n{}",
        "0123456789".repeat(200),
        "a\n".repeat(400)
    ));
    e.mode = Source;
    press(&mut e, K::End, M::NONE);
    let before = draw(&mut e, 80, 24, Tier::T3);
    assert!(row(&before, 3).contains("↪"));
    click(&mut e, 9, 3);
    let after = draw(&mut e, 80, 24, Tier::T3);
    assert_eq!(row(&before, 3), row(&after, 3));
}
#[test]
fn dangerous_controls_are_visible_even_inside_links() {
    let mut e = editor("[link](a\u{202e}b)\nx\u{200c}y\u{200d}z");
    e.mode = Reading;
    e.page.prefs.special = SpecialChars::Important;
    let b = draw(&mut e, 80, 24, Tier::T3);
    assert!(screen(&b).contains("⇄"));
    assert!(screen(&b).contains("x¦y¦z"));
}
#[test]
fn fences_have_fill_or_low_tier_edges() {
    let mut e = editor("```rs\nlet value = 42;\n```");
    e.mode = Reading;
    for tier in [Tier::T3, Tier::T2, Tier::T1, Tier::T0] {
        let b = draw(&mut e, 80, 24, tier);
        let text = screen(&b);
        assert!(text.contains("let value = 42;"));
        match tier {
            Tier::T3 | Tier::T2 => {
                assert!(!text.contains(['╭', '╮', '╰', '╯']));
                assert_eq!(
                    Some(b[(50, 3)].bg),
                    Theme::new(PaletteName::Midnight, tier).code().bg
                );
            }
            Tier::T1 => assert!(text.contains('╭')),
            Tier::T0 => assert!(row(&b, 3).contains('+') && row(&b, 3).contains("rs")),
        }
    }
}

#[test]
fn collapsed_blank_navigation_and_revision_caches() {
    let mut e = editor(&format!("# First{}## Last", "\n".repeat(10_000)));
    e.mode = Live;
    e.set_viewport(80, 24);
    assert_eq!(e.current_heading_index(), Some((1, 2)));
    e.page_contribution().ruler_markers(Default::default());
    let rev = e.revision();
    e.page_vertical(true, 1);
    if e.cursor_row == 1 {
        e.page_vertical(true, 1);
    }
    assert_eq!(e.cursor_row, 10_000);
    assert_eq!(e.current_heading_index(), Some((2, 2)));
    assert_eq!(e.revision(), rev);
    assert!(e.cached_manual_wrap_col.get().is_some());
    e.apply_doc_edit(0..1, "a");
    assert!(e.cached_outline.get().is_none());
    assert!(e.cached_manual_wrap_col.get().is_none());
    assert_eq!(e.document_outline().blanks.len(), 1);
    assert_eq!(e.section_tree().len(), 1);
    assert_eq!(e.section_tree()[0].label, "Last");
    e.undo();
    assert_eq!(e.section_tree()[0].label, "First");
}

#[test]
fn live_gap_typing_preserves_both_boundaries() {
    for n in [1, 3] {
        let original = format!("one{}two", "\n".repeat(n + 1));
        let mut e = editor(&original);
        e.mode = Live;
        e.page.prefs.paragraph_spacing = 1;
        e.cursor_row = 1;
        for c in "юx".chars() {
            press(&mut e, K::Char(c), M::NONE);
        }
        assert!(e.value().starts_with("one\n\nюx\n\n"));
        assert!(e.value().ends_with("\n\ntwo"));
        e.undo();
        e.undo();
        assert_eq!(e.value(), original);
    }
}
#[test]
fn live_gap_join_is_one_edit_and_source_is_raw() {
    let original = "one\n\n\n\ntwo";
    for key in [K::Backspace, K::Delete] {
        let mut e = editor(original);
        e.mode = Live;
        e.cursor_row = 1;
        press(&mut e, key, M::NONE);
        assert_eq!(e.value(), "one two");
        e.undo();
        assert_eq!(e.value(), original);
        assert!(!e.is_dirty());
        e.mode = Source;
        press(&mut e, key, M::NONE);
        assert_eq!(e.value(), "one\n\n\ntwo");
    }
}
#[test]
fn live_gap_at_structural_block_only_moves() {
    for block in [
        "# Title",
        "- item",
        "> quoted",
        "```\ncode\n```",
        "| a | b |\n|---|---|\n| 1 | 2 |",
    ] {
        for key in [K::Backspace, K::Delete] {
            let text = format!("{block}\n\n\nnext");
            let mut e = editor(&text);
            e.mode = Live;
            let first = block.lines().count();
            e.cursor_row = first;
            let rev = e.revision();
            press(&mut e, key, M::NONE);
            assert_eq!(e.value(), text);
            assert_eq!(e.revision(), rev);
            assert_eq!(
                (e.cursor_row, e.cursor_col),
                if key == K::Delete {
                    (first + 2, 0)
                } else {
                    (first - 1, block.lines().last().unwrap().len())
                }
            );
        }
    }
}
#[test]
fn live_compact_enter_cleanup_preserves_typed_content() {
    for compact in [false, true] {
        for key in [K::Up, K::Down] {
            let mut e = editor("one\ntwo");
            e.mode = Live;
            e.set_viewport(80, 24);
            e.page.prefs.compact = compact;
            e.page.prefs.paragraph_spacing = u16::from(compact);
            e.cursor_col = 3;
            press(&mut e, K::Enter, M::NONE);
            assert_eq!(e.value(), "one\n\ntwo");
            press(&mut e, key, M::NONE);
            assert_eq!(e.value(), "one\ntwo");
            assert!(!e.is_dirty());
            assert_eq!(e.cursor_row, usize::from(key == K::Down));
            e.cursor_row = 0;
            e.cursor_col = 3;
            press(&mut e, K::Enter, M::NONE);
            press(&mut e, K::Char('x'), M::NONE);
            press(&mut e, K::Up, M::NONE);
            assert!(e.value().contains("x"));
        }
    }
}

#[path = "sheet_tests.rs"]
mod sheet_tests;

#[path = "w6_synergy_tests.rs"]
mod w6_synergy_tests;

#[test]
fn backspace_before_heading_moves_rendered_caret_without_edit() {
    for text in ["prev\n\n# Heading", "prev\n# Heading"] {
        let mut e = editor(text);
        e.set_mode(Live);
        e.cursor_row = e.line_count() - 1;
        let revision = e.revision();
        press(&mut e, K::Backspace, M::NONE);
        assert_eq!(e.value(), text);
        assert!(!e.is_dirty());
        assert_eq!(e.revision(), revision);
        let b = draw(&mut e, 120, 36, Tier::T3);
        let pos = e.position();
        assert_eq!((pos.line, pos.col), (0, 4));
        let y = (0..36).find(|&y| row(&b, y).contains("prev")).unwrap();
        let x = row(&b, y).find("prev").unwrap() + pos.col;
        assert!(
            b[(x as u16, y)]
                .modifier
                .contains(Modifier::REVERSED | Modifier::UNDERLINED)
        );
    }
}

#[test]
fn reading_table_status_tracks_first_visible_column() {
    let mut e = editor(&format!(
        "| First | Second | Last |\n| --- | --- | --- |\n| 111 | 222 | {} |",
        "x".repeat(90)
    ));
    e.set_mode(Reading);
    for _ in 0..2 {
        let b = screen(&draw(&mut e, 80, 24, Tier::T3));
        assert!(b.contains("│ First") && !b.contains("‹"), "{b}");
        assert_eq!(e.position().col, 0);
        press(&mut e, K::Right, M::NONE);
        let b = screen(&draw(&mut e, 80, 24, Tier::T3));
        assert!(
            b.contains("‹") && b.contains("│ Second") && !b.contains("First"),
            "{b}"
        );
        assert_eq!(e.position().col, 1);
        e.set_mode(Live);
        e.set_mode(Reading);
    }
}

#[test]
fn ambiguous_wide_page_marks_and_scrollbar_are_single_cell() {
    use crate::commands::tree::tui::settings::page_prefs::AmbiguousWidth;
    use unicode_width::UnicodeWidthStr;
    let mut e = editor(&"text  here  \nnext line\n".repeat(60));
    e.zen = true;
    e.page.prefs.shell.ambiguous_width = AmbiguousWidth::Wide;
    e.page.prefs.special = SpecialChars::All;
    let b = draw(&mut e, 80, 24, Tier::T3);
    assert!(b.content.iter().any(|c| c.symbol() == "|"));
    for cell in &b.content {
        assert!(cell.symbol().width_cjk() <= 1, "{}", cell.symbol());
    }
}

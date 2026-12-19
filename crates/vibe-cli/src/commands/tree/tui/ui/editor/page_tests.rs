#![deny(unsafe_code)]
use super::{wrap::LaidOutLine, *};
use crate::commands::tree::tui::{
    settings::page_prefs::PagePrefs,
    theme::{PaletteName, Theme, Tier},
};
use ratatui_core::{buffer::Buffer, layout::Rect, style::Style};
fn layout(text: &str, width: u16, marks: bool) -> LaidOutLine {
    LaidOutLine::build_page(
        text,
        &[],
        RevealPolicy::Cursor,
        &[],
        WrapMode::Word,
        width,
        4,
        Style::new(),
        Some(marks),
    )
}
#[test]
fn injected_marks_roundtrip_without_changing_raw_search_or_copy() {
    let text = "a\u{202e}b\u{2069}c\u{200d}d\u{200b}\u{ad}\u{feff}\u{2060}\x01\r";
    let line = layout(text, 80, true);
    assert_eq!(line.rows[0].width as usize, text.chars().count() + 2);
    for raw in 0..=text.chars().count() {
        let (r, x) = line.raw_to_visual(raw);
        assert_eq!(line.visual_to_raw(r, x), raw);
    }
    let mut w = TextEditorWidget::from_str(text);
    w.set_page(&PagePrefs::default(), None, None);
    w.execute(EditorCommand::SelectAll);
    assert_eq!(w.selected_raw_text(), text);
    assert_eq!(w.search_raw("⇄"), None);
    assert_eq!(w.search_raw("\u{202e}"), Some(1..2));
}
#[test]
fn shared_breaks_preserve_glue_and_use_code_indent() {
    for glue in ["\u{a0}", "\u{202f}", "\u{2011}", "\u{2060}"] {
        let line = layout(&format!("  abc xx{glue}yy next"), 9, false);
        assert_eq!(line.rows[1].indent, 4);
        assert_eq!(line.raw_to_visual(6).0, line.raw_to_visual(10).0);
    }
    for visible in [false, true] {
        let line = layout("abc\u{ad}def", 4, visible);
        assert_eq!(line.rows[0].cells.last().unwrap().grapheme, "-");
    }
}
#[test]
fn visual_scroll_band_mouse_freeze_and_page_overlap() {
    let mut w = TextEditorWidget::from_str(&"abcd ".repeat(400));
    w.set_page(&PagePrefs::default(), None, None);
    w.set_chrome(true, false, false);
    let area = Rect::new(0, 0, 32, 12);
    let theme = Theme::new(PaletteName::Midnight, Tier::T3);
    let mut buf = Buffer::empty(area);
    w.draw(area, &theme, &mut buf);
    for _ in 0..15 {
        w.execute(EditorCommand::MoveDown);
    }
    w.draw(area, &theme, &mut buf);
    assert_eq!(w.cursor_screen_pos().unwrap().1, 8);
    assert_eq!(w.scroll_subrow(), 7);
    assert_eq!(buf[(2, 0)].symbol(), "↪");
    w.execute(EditorCommand::PageDown);
    w.draw(area, &theme, &mut buf);
    assert_eq!(w.scroll_subrow(), 17);
    w.execute(EditorCommand::PageUp);
    w.draw(area, &theme, &mut buf);
    assert_eq!(w.scroll_subrow(), 7);
    assert!(w.click_at(area, 10, 0, false, &theme));
    w.draw(area, &theme, &mut buf);
    assert_eq!(w.scroll_subrow(), 7);
    w.execute(EditorCommand::MoveRight);
    w.draw(area, &theme, &mut buf);
    assert_eq!(w.scroll_subrow(), 4);
    w.execute(EditorCommand::MoveDocEnd);
    w.draw(area, &theme, &mut buf);
    assert_eq!(w.cursor_screen_pos().unwrap().1, 8);
}
#[test]
fn full_row_end_keeps_caret() {
    let mut w = TextEditorWidget::from_str("1234567890");
    w.set_chrome(false, false, false);
    w.set_page(&PagePrefs::default(), None, None);
    w.execute(EditorCommand::MoveDocEnd);
    let area = Rect::new(0, 0, 10, 2);
    w.draw(
        area,
        &Theme::new(PaletteName::Midnight, Tier::T0),
        &mut Buffer::empty(area),
    );
    assert_eq!(w.cursor_screen_pos(), Some((9, 0)));
}

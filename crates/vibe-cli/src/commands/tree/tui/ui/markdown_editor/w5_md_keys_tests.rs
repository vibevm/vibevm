use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers as M};

use super::MarkdownEditor;
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::theme::{PaletteName, Theme, Tier},
};

#[test]
fn markdown_editor_unifies_ctrl_g_goto_ctrl_d_duplicate_and_f9_menu() {
    let mut ed = MarkdownEditor::new("first\nsecond\nthird", "doc.md", UiLang::En);

    // Ctrl+G opens Go-to-line bar; typing "3" + Enter jumps to line index 2 ("third").
    let _ = ed.handle_key(KeyEvent::new(K::Char('g'), M::CONTROL));
    let _ = ed.handle_key(KeyEvent::new(K::Char('3'), M::NONE));
    let _ = ed.handle_key(KeyEvent::new(K::Enter, M::NONE));
    assert_eq!(ed.cursor_row, 2);

    // Ctrl+D duplicates the current line ("third") instead of inserting strikethrough.
    let _ = ed.handle_key(KeyEvent::new(K::Char('d'), M::CONTROL));
    assert_eq!(ed.line_count(), 4);
    assert_eq!(ed.line_text(2), "third");
    assert_eq!(ed.line_text(3), "third");
    assert_eq!(ed.cursor_row, 3);

    // Alt+S still applies strikethrough and Alt+G still inserts image markdown.
    let mut ed2 = MarkdownEditor::new("word", "doc.md", UiLang::En);
    let _ = ed2.handle_key(KeyEvent::new(K::Char('s'), M::ALT));
    assert!(ed2.value().contains("~~word~~"));
    let mut ed3 = MarkdownEditor::new("", "doc.md", UiLang::En);
    let _ = ed3.handle_key(KeyEvent::new(K::Char('g'), M::ALT));
    assert!(ed3.value().contains("!["));

    // F9 opens actions menu with modal_surface and without '>' marker on T3.
    let _ = ed.handle_key(KeyEvent::new(K::F(9), M::NONE));
    let t3 = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let area = Rect::new(0, 0, 100, 28);
    let mut buf = Buffer::empty(area);
    ed.render(area, &mut buf, &t3);
    let text: String = (0..area.height)
        .map(|y| {
            (0..area.width)
                .map(|x| buf[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains("Save") && text.contains("Ctrl+G") && text.contains("Ctrl+D"));
    assert!(
        !text.contains("> Save"),
        "T3 F9 menu must use full-width highlight, not '>' marker"
    );
    let _ = ed.handle_key(KeyEvent::new(K::Esc, M::NONE));
}

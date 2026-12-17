use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers as M};

use super::{MarkdownEditor, PreviewMode};
use crate::commands::{tg_i18n::UiLang, tree::tui::theme::Theme};

fn make_large_markdown(approx_bytes: usize) -> String {
    let mut out = String::with_capacity(approx_bytes + 256);
    let mut i = 0usize;
    while out.len() < approx_bytes {
        out.push_str(&format!(
            "## Section {i}\nParagraph with [link](https://example.org/{i}) and **bold** text.\n```rust\nlet v_{i} = {i};\n```\n"
        ));
        i += 1;
    }
    out
}

#[test]
fn markdown_editor_viewport_bounds_layout_across_all_four_modes_on_large_doc() {
    let text = make_large_markdown(100 * 1024);
    let total_lines = text.lines().count();
    assert!(total_lines > 2_000);

    let mut editor = MarkdownEditor::new(&text, "large.md", UiLang::En);
    assert_eq!(editor.metrics_telegram_parse_count(), 0);
    let initial_words = editor.word_count();
    let initial_chars = editor.char_count();
    assert!(initial_words > 5_000);
    assert!(initial_chars > 90_000);

    let area = Rect::new(0, 0, 120, 36);
    let theme = Theme::default();
    let mut buf = Buffer::empty(area);

    for mode in [
        PreviewMode::Live,
        PreviewMode::Split,
        PreviewMode::Source,
        PreviewMode::Reading,
    ] {
        editor.mode = mode;
        editor.render(area, &mut buf, &theme);
        let _ = editor.handle_key(KeyEvent::new(K::Down, M::NONE));
        editor.render(area, &mut buf, &theme);
        assert!(
            editor.last_layout_lines() > 0 && editor.last_layout_lines() <= 160,
            "mode {mode:?} laid out {} lines out of {total_lines} (expected viewport-bounded <= 160)",
            editor.last_layout_lines()
        );
    }
    assert_eq!(editor.metrics_telegram_parse_count(), 0);

    // Edit + undo updates rope, metrics, and dirty flag accurately.
    editor.mode = PreviewMode::Live;
    let _ = editor.handle_key(KeyEvent::new(K::Char(' '), M::NONE));
    let _ = editor.handle_key(KeyEvent::new(K::Char('x'), M::NONE));
    assert!(editor.is_dirty());
    assert_eq!(editor.char_count(), initial_chars + 2);
    let _ = editor.handle_key(KeyEvent::new(K::Char('z'), M::CONTROL));
    let _ = editor.handle_key(KeyEvent::new(K::Char('z'), M::CONTROL));
    assert!(!editor.is_dirty());
    assert_eq!(editor.char_count(), initial_chars);
    assert_eq!(editor.word_count(), initial_words);
}

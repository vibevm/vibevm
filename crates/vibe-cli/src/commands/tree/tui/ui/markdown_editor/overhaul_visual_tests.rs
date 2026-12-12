use super::*;
use crate::commands::tree::tui::theme::Theme;
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

fn render(e: &mut MarkdownEditor, width: u16, t: &Theme) -> Buffer {
    let mut b = Buffer::empty(Rect::new(0, 0, width, 20));
    e.render(b.area, &mut b, t);
    b
}
fn row(b: &Buffer, y: u16) -> String {
    (0..b.area.width).map(|x| b[(x, y)].symbol()).collect()
}
#[test]
fn clicking_wide_image_fallback_and_formatting_never_panics() {
    for (text, label) in [
        ("heading\n![x](a)", "Image not found: a"),
        ("heading\n|x|\n|long long long text|", "│ x"),
    ] {
        let mut e = MarkdownEditor::new(text, "README.md", UiLang::En);
        let b = render(&mut e, 80, &Theme::default());
        let &(rect, _, _) = e
            .mouse_cells
            .iter()
            .find(|(r, n, _)| *n == 1 && row(&b, r.y).contains(label))
            .unwrap();
        e.handle_mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: rect.x + 14,
            row: rect.y,
            modifiers: KeyModifiers::NONE,
        });
        assert_eq!(e.cursor_row, 1);
        let col = e.cursor_col;
        e.handle_key(KeyEvent::new(KeyCode::Char('b'), KeyModifiers::CONTROL));
        assert!(col <= text.lines().nth(1).unwrap().len());
    }
}

use crate::commands::tree::tui::theme::{PaletteName, Tier};
use ratatui_core::style::Modifier;
fn key(e: &mut MarkdownEditor, n: u8) -> EditorOutcome {
    e.handle_key(KeyEvent::new(KeyCode::F(n), KeyModifiers::NONE))
}
#[test]
fn frame_caret_and_session() {
    let mut e = MarkdownEditor::new("one\ntwo", "README.md", UiLang::En);
    assert_eq!(key(&mut e, 10), EditorOutcome::Cancel);
    e.set_cursor_line(99);
    assert_eq!((e.cursor_row, e.cursor_col), (1, 0));
    assert!(!e.is_dirty());
    e.handle_key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
    let t = Theme::default();
    let b = render(&mut e, 80, &t);
    assert!(row(&b, 2).contains("╔═ README.md * ") && row(&b, 17).contains("═╝"));
    let (r, _, _) = e
        .mouse_cells
        .iter()
        .find(|(_, n, c)| (*n, *c) == (1, 1))
        .unwrap();
    let caret = &b[(r.x, r.y)];
    assert_eq!(Some(caret.bg), t.selection().bg);
    assert!(!caret.modifier.contains(Modifier::REVERSED));
    let ascii = render(&mut e, 80, &Theme::new(PaletteName::RosePine, Tier::T0));
    assert!(row(&ascii, 2).contains("+- README.md * "));
    assert_eq!(key(&mut e, 2), EditorOutcome::Accept("one\nxtwo".into()));
    assert_eq!(key(&mut e, 10), EditorOutcome::PromptDiscard);
    e.mark_saved();
    assert_eq!(key(&mut e, 10), EditorOutcome::Cancel);
}
#[test]
fn split_and_table() {
    let mut e = MarkdownEditor::new("one\n|界|a|\n|---|---|\n|x|", "T", UiLang::En);
    e.width_mode = EditorWidthMode::FitToScreen;
    let t = Theme::default();
    key(&mut e, 4);
    let b = render(&mut e, 80, &t);
    assert_eq!(b[(40, 2)].symbol(), "╦");
    assert!((3..17).all(|y| b[(40, y)].symbol() == "║"));
    assert_eq!(b[(40, 17)].symbol(), "╩");
    for y in [4, 6] {
        assert_eq!(b[(46, y)].symbol(), "│");
        assert_eq!(b[(50, y)].symbol(), "│");
    }
    assert_eq!(b[(50, 5)].symbol(), "┤");
    assert!(!row(&render(&mut e, 40, &t), 2).contains('╦'));
    assert_eq!(e.mode, PreviewMode::Split);
    e.handle_key(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::ALT));
    assert_eq!(e.mode, PreviewMode::Live);
    key(&mut e, 4);
    key(&mut e, 3);
    assert_eq!(e.mode, PreviewMode::Source);
}

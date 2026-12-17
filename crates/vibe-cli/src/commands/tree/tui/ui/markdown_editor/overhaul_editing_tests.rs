use super::*;
use KeyCode::*;
const C: KeyModifiers = KeyModifiers::CONTROL;
const S: KeyModifiers = KeyModifiers::SHIFT;
const N: KeyModifiers = KeyModifiers::NONE;
fn key(e: &mut MarkdownEditor, code: KeyCode, mods: KeyModifiers) -> EditorOutcome {
    e.handle_key(KeyEvent::new(code, mods))
}
#[test]
fn sticky_visual_column_survives_short_line_and_ctrl_c_copies_selection() {
    let mut e = MarkdownEditor::new("abcdefghij\nx\nabcdefghij", "doc.md", UiLang::En);
    e.cursor_col = 8;
    key(&mut e, Down, N);
    assert_eq!((e.cursor_row, e.cursor_col), (1, 1));
    key(&mut e, Down, N);
    assert_eq!((e.cursor_row, e.cursor_col), (2, 8));
    e.cursor_col = 6;
    for _ in 0..3 {
        key(&mut e, Left, S);
    }
    key(&mut e, Char('c'), C);
    assert_eq!(e.value(), "abcdefghij\nx\nabcdefghij");
    key(&mut e, Up, N);
    key(&mut e, Char('v'), C);
    assert_eq!(e.line_text(1), "xdef");
}
#[test]
fn wrapped_drag_cut_and_paste() {
    use ratatui_crossterm::crossterm::event::{MouseButton, MouseEvent, MouseEventKind as M};
    let mut e = MarkdownEditor::new("abcdefghijklm\nz", "doc", UiLang::En);
    e.set_viewport(10, 4);
    e.cursor_col = 2;
    key(&mut e, Down, N);
    assert_eq!(e.cursor_col, 12);
    key(&mut e, End, C);
    assert_eq!((e.cursor_row, e.cursor_col), (1, 1));
    key(&mut e, Home, C);
    assert_eq!((e.cursor_row, e.cursor_col), (0, 0));
    e.mouse_cells
        .push((ratatui_core::layout::Rect::new(0, 0, 2, 1), 0, 1));
    e.mouse_cells
        .push((ratatui_core::layout::Rect::new(2, 0, 1, 1), 0, 3));
    for (column, kind) in [
        (0, M::Down(MouseButton::Left)),
        (2, M::Drag(MouseButton::Left)),
    ] {
        e.handle_mouse(MouseEvent {
            kind,
            column,
            row: 0,
            modifiers: N,
        });
    }
    key(&mut e, Char('x'), C);
    assert_eq!(e.take_osc52_sequence().unwrap(), "\x1b]52;c;YmM=\x07");
    e.handle_paste("é\r\n\t!");
    assert_eq!(e.value(), "aé\n  !defghijklm\nz");
    key(&mut e, Char('z'), C);
    assert_eq!(e.value(), "adefghijklm\nz");
    key(&mut e, Char('c'), C);
    assert!(e.value().starts_with("`a"));
}
#[test]
fn find_and_replace() {
    let mut e = MarkdownEditor::new("a A", "doc", UiLang::En);
    key(&mut e, F(7), N);
    key(&mut e, Char('a'), N);
    key(&mut e, Enter, N);
    assert_eq!(e.cursor_col, 2);
    key(&mut e, F(3), S);
    assert_eq!(e.cursor_col, 0);
    assert_eq!(key(&mut e, Esc, N), EditorOutcome::Keep);
    key(&mut e, Char('f'), C);
    key(&mut e, Char('r'), C);
    key(&mut e, Tab, N);
    key(&mut e, Char('b'), N);
    key(&mut e, Char('a'), KeyModifiers::ALT);
    assert_eq!(e.value(), "b b");
    key(&mut e, Esc, N);
    key(&mut e, Char('z'), C);
    assert_eq!(e.value(), "a A");
}

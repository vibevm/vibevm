use super::CommitMessageBuf;
use crate::commands::tree::tui::theme::{PaletteName, Theme, Tier};
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers as M};

fn key(code: K, modifiers: M) -> KeyEvent {
    KeyEvent::new(code, modifiers)
}

#[test]
fn word_jump_selection_redo_and_atomic_paste_undo() {
    let mut buf = CommitMessageBuf::default();
    buf.insert("alpha beta");
    assert_eq!(buf.text(), "alpha beta");

    // Word jump + selection replacement prove TextEditorWidget backs CommitMessageBuf.
    buf.key(key(K::Left, M::CONTROL));
    for _ in 0..4 {
        buf.key(key(K::Right, M::SHIFT));
    }
    buf.key(key(K::Char('X'), M::SHIFT));
    assert_eq!(buf.text(), "alpha X");

    buf.key(key(K::Char('z'), M::CONTROL));
    assert_eq!(buf.text(), "alpha beta");
    buf.key(key(K::Char('y'), M::CONTROL));
    assert_eq!(buf.text(), "alpha X");

    // Multiline paste is a single atomic undo step.
    buf.insert("\nbody\nlast");
    assert_eq!(buf.line_count(), 3);
    assert_eq!(buf.text(), "alpha X\nbody\nlast");
    buf.key(key(K::Char('z'), M::CONTROL));
    assert_eq!(buf.text(), "alpha X");
    assert_eq!(buf.line_count(), 1);
}

#[test]
fn draw_scrolls_and_only_paints_caret_when_focused() {
    let mut msg = CommitMessageBuf::default();
    msg.set_lines(vec![
        "l1".into(),
        "l2".into(),
        "l3".into(),
        "l4".into(),
        "l5".into(),
    ]);
    for _ in 0..4 {
        msg.key(key(K::Down, M::NONE));
    }
    assert_eq!(msg.cursor_row_col().0, 4);

    let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let area = Rect::new(0, 0, 20, 2);
    let mut focused = Buffer::empty(area);
    let mut unfocused = Buffer::empty(area);
    msg.draw(area, &mut focused, &theme, true);
    msg.draw(area, &mut unfocused, &theme, false);

    let text: String = (0..area.height)
        .map(|y| {
            (0..area.width)
                .map(|x| focused[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        text.contains("l5"),
        "expected viewport to scroll to l5, got:\n{text}"
    );
    assert_ne!(
        focused.content, unfocused.content,
        "focused draw must paint caret while unfocused draw does not"
    );
}

#[test]
fn set_lines_lines_vec_and_subject_len() {
    let mut msg = CommitMessageBuf::default();
    msg.set_lines(vec!["hello".into(), "world".into()]);
    assert_eq!(msg.lines_vec(), vec!["hello", "world"]);
    assert_eq!(msg.subject_len(), 5);
    assert_eq!(msg.text(), "hello\nworld");
}

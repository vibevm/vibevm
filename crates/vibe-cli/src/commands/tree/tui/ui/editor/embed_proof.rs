use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Style},
};
use smallvec::SmallVec;

use super::{
    EditPolicy, EditorAction, EditorCommand, FillerMapProjection, RevealPolicy, TextDocument,
    TextEditorWidget, VirtualInsert, VirtualRow,
    decorations::{DecorationKind, DecorationProvider, DecorationSpan},
};
use crate::commands::tree::tui::theme::{PaletteName, Theme, Tier};

struct LinkConcealProvider;

impl DecorationProvider for LinkConcealProvider {
    fn decorate_line(
        &self,
        rope: &ropey::Rope,
        line: usize,
        _theme: &Theme,
        out: &mut SmallVec<[DecorationSpan; 8]>,
    ) {
        let text = rope.line(line).to_string();
        if text.starts_with("[docs](https://v)") {
            out.push(DecorationSpan {
                char_range: 0..1,
                kind: DecorationKind::Conceal,
                priority: 10,
                reveal_range: Some(0..17),
                action: None,
                diagnostic: None,
            });
            out.push(DecorationSpan {
                char_range: 5..17,
                kind: DecorationKind::Replace {
                    text: " ↗".into(),
                    style: Style::new().fg(Color::Cyan),
                },
                priority: 10,
                reveal_range: Some(0..17),
                action: None,
                diagnostic: None,
            });
        }
    }
}

fn row_text(buf: &Buffer, area: Rect, row: u16) -> String {
    let mut s = String::new();
    for x in area.x..area.x + area.width {
        s.push_str(buf[(x, area.y + row)].symbol());
    }
    s
}

#[test]
fn dual_pane_diff_embed_synced_scroll_and_edit_policy() {
    let theme_t3 = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let theme_t0 = Theme::new(PaletteName::MisanthropicDark, Tier::T0);

    let mut left = TextEditorWidget::from_str("old-0\nold-1\nold-2\nold-3\n");
    left.set_edit_policy(EditPolicy::ReadOnly);
    left.set_chrome(true, false, false);
    left.set_projection(Box::new(FillerMapProjection::new(vec![VirtualInsert {
        after_line: Some(0),
        rows: vec![VirtualRow::Filler {
            label: "added".into(),
            height_index: 0,
        }],
    }])));

    let mut right = TextEditorWidget::from_str("new-0\nnew-1\nnew-2\nnew-3\n");
    right.set_edit_policy(EditPolicy::EditableRegions(vec![1..3]));
    right.set_chrome(true, false, false);
    right.set_projection(Box::new(FillerMapProjection::new(vec![VirtualInsert {
        after_line: Some(1),
        rows: vec![
            VirtualRow::Filler {
                label: "deleted".into(),
                height_index: 0,
            },
            VirtualRow::Filler {
                label: "deleted".into(),
                height_index: 1,
            },
        ],
    }])));

    // ReadOnly pane rejects edits.
    assert_eq!(
        left.execute(EditorCommand::InsertChar('X')),
        EditorAction::None
    );
    assert_eq!(left.document().version(), 0);

    // EditableRegions rejects line 0, allows line 1.
    assert_eq!(
        right.execute(EditorCommand::InsertChar('X')),
        EditorAction::None
    );
    assert_eq!(right.document().line_text(0), "new-0");
    right.execute(EditorCommand::MoveDown);
    assert!(matches!(
        right.execute(EditorCommand::InsertChar('!')),
        EditorAction::Edited(_)
    ));
    assert_eq!(right.document().line_text(1), "!new-1");

    // Synced dual-pane render into a shared buffer on both T3 and T0.
    let full = Rect::new(0, 0, 100, 12);
    let left_area = Rect::new(0, 0, 50, 12);
    let right_area = Rect::new(50, 0, 50, 12);
    left.set_scroll_top(0);
    right.set_scroll_top(0);

    let mut buf = Buffer::empty(full);
    left.draw(left_area, &theme_t3, &mut buf);
    right.draw(right_area, &theme_t3, &mut buf);
    assert!(row_text(&buf, left_area, 0).contains("old-0"));
    assert!(row_text(&buf, right_area, 1).contains("!new-1"));
    assert!(left.wrap_calls_last_frame() <= 12);
    assert!(right.wrap_calls_last_frame() <= 12);

    let mut buf_t0 = Buffer::empty(full);
    left.draw(left_area, &theme_t0, &mut buf_t0);
    right.draw(right_area, &theme_t0, &mut buf_t0);
    assert!(row_text(&buf_t0, right_area, 1).contains("!new-1"));
}

#[test]
fn conceal_replace_reveal_on_cursor_and_raw_search_copy_overlay_anchor() {
    let theme = Theme::default();
    let doc = TextDocument::from_str("[docs](https://v) tail\nsecond line\n", None);
    let mut widget = TextEditorWidget::new(doc);
    widget.set_chrome(false, false, false);
    widget.set_reveal_policy(RevealPolicy::Cursor);
    widget.decorations_mut().push(Box::new(LinkConcealProvider));

    // Move cursor to line 1 so line 0 is collapsed.
    widget.execute(EditorCommand::MoveDown);
    let saved = widget.position(2);
    assert_eq!(saved.line, 1);
    assert_eq!(saved.view_mode, 2);

    let area = Rect::new(0, 0, 60, 6);
    let mut buf = Buffer::empty(area);
    widget.draw(area, &theme, &mut buf);
    assert!(row_text(&buf, area, 0).starts_with("docs ↗ tail"));
    let anchor = widget
        .cursor_screen_pos()
        .expect("cursor visible on line 1");
    assert_eq!(anchor.1, 1);

    // Raw search finds the hidden URL even while collapsed.
    assert_eq!(widget.search_raw("https://v"), Some(7..16));

    // Move cursor back onto line 0 (col 0..17): raw source reveals immediately.
    widget.execute(EditorCommand::MoveUp);
    let mut buf_revealed = Buffer::empty(area);
    widget.draw(area, &theme, &mut buf_revealed);
    assert!(row_text(&buf_revealed, area, 0).starts_with("[docs](https://v) tail"));

    // Select raw line 0 and copy: clipboard receives raw Markdown, not collapsed text.
    widget.execute(EditorCommand::MoveLineStart);
    widget.execute(EditorCommand::SelectLineEnd);
    assert_eq!(widget.selected_raw_text(), "[docs](https://v) tail");
    widget.execute(EditorCommand::Copy);
    assert_eq!(
        widget.clipboard_paste().as_deref(),
        Some("[docs](https://v) tail")
    );

    // NavigationStack position restore returns to line 1.
    widget.restore_position(saved);
    assert_eq!(widget.position(2).line, 1);
}

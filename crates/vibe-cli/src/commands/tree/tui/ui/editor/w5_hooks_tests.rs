use ratatui_core::{buffer::Buffer, layout::Rect, style::Modifier};

use super::{
    BlockRowRenderer, EditDelta, FillerMapProjection, SelectionSet, TextDocument, TextEditorWidget,
    VirtualInsert, VirtualRow,
};
use crate::commands::tree::tui::theme::{PaletteName, Theme, Tier};

struct StampBlockRenderer;

impl BlockRowRenderer for StampBlockRenderer {
    fn render_block_row(
        &self,
        owner_line: usize,
        block_id: u64,
        row_index: usize,
        area: Rect,
        theme: &Theme,
        buf: &mut Buffer,
    ) {
        let label = format!("IMG:{owner_line}:{block_id}:{row_index}");
        buf.set_stringn(area.x, area.y, label, area.width.into(), theme.text());
    }
}

#[test]
fn block_row_renderer_caret_style_and_undo_limit_work_cleanly() {
    let mut doc = TextDocument::with_undo_limit("one\ntwo\n", None, 2);
    assert!(doc.is_at_saved());
    assert_eq!(doc.undo_len(), 0);
    let _ = doc.replace_range(
        0..0,
        "a",
        SelectionSet::point(0),
        SelectionSet::point(1),
        "t",
    );
    let _ = doc.replace_range(
        1..1,
        "b",
        SelectionSet::point(1),
        SelectionSet::point(2),
        "t",
    );
    let _ = doc.replace_range(
        2..2,
        "c",
        SelectionSet::point(2),
        SelectionSet::point(3),
        "t",
    );
    assert_eq!(doc.undo_len(), 2);
    assert!(!doc.is_at_saved());
    let _ = doc.undo();
    assert_eq!(doc.undo_len(), 1);
    assert_eq!(doc.redo_len(), 1);

    let mut widget = TextEditorWidget::from_str("hello\nworld\n");
    widget.set_chrome(false, false, false);
    widget.set_paint_caret(true);
    widget.set_surface_fill(true);
    widget.set_block_renderer(Box::new(StampBlockRenderer));
    widget.set_projection(Box::new(FillerMapProjection::new(vec![VirtualInsert {
        after_line: Some(0),
        rows: vec![VirtualRow::BlockRow {
            owner_line: 0,
            block_id: 42,
            row_index: 0,
        }],
    }])));

    let t3 = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let area = Rect::new(0, 0, 40, 6);
    let mut buf = Buffer::empty(area);
    widget.draw(area, &t3, &mut buf);

    let row1: String = (0..40).map(|x| buf[(x, 1)].symbol()).collect();
    assert!(row1.starts_with("IMG:0:42:0"));
    assert_eq!(buf[(0, 0)].bg, t3.selection().bg.unwrap());
    assert!(!buf[(0, 0)].modifier.contains(Modifier::REVERSED));

    let t0 = Theme::new(PaletteName::MisanthropicDark, Tier::T0);
    let mut buf_t0 = Buffer::empty(area);
    widget.draw(area, &t0, &mut buf_t0);
    assert!(buf_t0[(0, 0)].modifier.contains(Modifier::REVERSED));
    assert!(buf_t0[(0, 0)].modifier.contains(Modifier::UNDERLINED));

    widget.set_scroll_subrow(1);
    assert_eq!(widget.scroll_subrow(), 1);
    let _ = EditDelta {
        start_line: 0,
        old_end_line: 0,
        new_end_line: 0,
        char_start: 0,
        old_char_len: 0,
        new_char_len: 0,
    };
}

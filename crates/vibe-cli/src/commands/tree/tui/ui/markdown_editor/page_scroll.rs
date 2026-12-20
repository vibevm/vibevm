#![deny(unsafe_code)]
use super::super::{KeyCode, KeyEvent, MarkdownEditor, PreviewMode};
use super::Row;

#[derive(Default)]
pub(in super::super) struct TableScroll {
    rows: std::ops::Range<usize>,
    source: usize,
    table_hscroll: usize,
    maximum: usize,
}
impl TableScroll {
    pub(super) fn update(&mut self, rows: &[Row], start: usize, h: usize, w: usize) {
        let Some(center) = (start..(start + h).min(rows.len()))
            .filter(|&i| rows[i].grid && rows[i].cols.len() > w)
            .min_by_key(|i| i.abs_diff(start + h / 2))
        else {
            *self = Self::default();
            return;
        };
        let mut range = center..center + 1;
        while range.start > 0 && rows[range.start - 1].grid {
            range.start -= 1;
        }
        while range.end < rows.len() && rows[range.end].grid {
            range.end += 1;
        }
        self.maximum = rows[range.clone()]
            .iter()
            .map(|r| r.cols.len().saturating_sub(w))
            .max()
            .unwrap_or_default();
        if !self.rows.is_empty() && self.source != rows[range.start].source {
            self.table_hscroll = 0;
        }
        self.source = rows[range.start].source;
        self.rows = range;
        self.table_hscroll = self.table_hscroll.min(self.maximum);
    }
    pub(super) fn offset(&self, row: usize) -> usize {
        if self.rows.contains(&row) {
            self.table_hscroll
        } else {
            0
        }
    }
}
impl MarkdownEditor {
    pub(in super::super) fn table_scroll_key(&mut self, key: KeyEvent) -> bool {
        if self.mode != PreviewMode::Reading
            || !key.modifiers.is_empty()
            || !matches!(key.code, KeyCode::Left | KeyCode::Right)
            || self.document_outline().tables.is_empty()
        {
            return false;
        }
        let table = &mut self.table_scroll;
        // Before the first draw the grid width is unknown; clamp during layout.
        table.table_hscroll = match key.code {
            KeyCode::Left => table.table_hscroll.saturating_sub(4),
            KeyCode::Right => table
                .table_hscroll
                .saturating_add(4)
                .min(if table.maximum == 0 {
                    usize::MAX
                } else {
                    table.maximum
                }),
            _ => return false,
        };
        true
    }
}

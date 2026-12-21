#![deny(unsafe_code)]
use super::super::editor_chrome::scroll;
use super::{TextEditorWidget, VirtualRow, WrapMode, wrap::LaidOutLine};
use ratatui_core::style::Style;
type Row = (usize, usize);
impl TextEditorWidget {
    pub(crate) fn resume_follow(&mut self) {
        self.page.scroll.key();
    }
    // Use the same scalar spans and reveal inputs as rendering.
    fn geometry(&mut self, line: usize) -> &LaidOutLine {
        if self.page.version != self.doc.version() {
            self.page.geometry.invalidate_all();
            self.page.version = self.doc.version();
        }
        let active = super::render::active_ranges(self, line);
        let spans = self
            .decorations
            .review
            .as_ref()
            .and_then(|r| r.0.get(&line))
            .map(Vec::as_slice)
            .unwrap_or_default();
        self.page.geometry.page_marks = self.layout_cache.page_marks;
        self.page.geometry.get_or_layout(
            self.doc.rope(),
            line,
            spans,
            self.reveal_policy,
            &active,
            self.wrap_mode,
            self.page.width,
            self.tab_width,
            Style::new(),
        )
    }
    fn count(&mut self, vrow: usize) -> usize {
        if self.wrap_mode != WrapMode::None
            && let Some(VirtualRow::DocLine(line)) =
                self.projection.row_at(self.doc.len_lines(), vrow)
        {
            return self.geometry(line).rows.len();
        }
        1
    }
    fn walk(&mut self, (mut line, mut sub): Row, mut n: usize, up: bool) -> Row {
        let total = self.projection.total_rows(self.doc.len_lines());
        line = line.min(total.saturating_sub(1));
        sub = sub.min(self.count(line) - 1);
        loop {
            if up {
                if sub >= n {
                    return (line, sub - n);
                }
                if line == 0 {
                    return (0, 0);
                }
                n -= sub + 1;
                line -= 1;
                sub = self.count(line) - 1;
            } else {
                let count = self.count(line);
                if n < count.saturating_sub(sub) {
                    return (line, n + sub);
                }
                if line + 1 >= total {
                    return (line, count - 1);
                }
                n -= count - sub;
                line += 1;
                sub = 0;
            }
        }
    }
    pub(super) fn vertical_move(
        &mut self,
        line: usize,
        col: usize,
        n: usize,
        up: bool,
        page: bool,
    ) -> usize {
        let (r, x) = self.geometry(line).raw_to_visual(col);
        let x = *self.page.goal.get_or_insert(x);
        let v = self.projection.doc_line_to_vrow(self.doc.len_lines(), line);
        let mut target = self.walk((v, r), n, up);
        if page {
            (self.scroll_top, self.scroll_subrow) =
                self.walk((self.scroll_top, self.scroll_subrow), n, up);
        }
        loop {
            let (vrow, s) = target;
            if let Some(VirtualRow::DocLine(l)) = self.projection.row_at(self.doc.len_lines(), vrow)
            {
                let layout = self.geometry(l);
                let row = &layout.rows[s];
                let mut at = row.indent;
                let mut candidate = None;
                for c in &row.cells {
                    if c.raw_char_start < c.raw_char_end {
                        if at > x && candidate.is_some() {
                            break;
                        }
                        candidate = Some(c.raw_char_start);
                        if x < at.saturating_add(c.width) {
                            break;
                        }
                    }
                    at = at.saturating_add(c.width);
                }
                if s + 1 == layout.rows.len()
                    && (row.cells.is_empty() || x >= row.width || candidate.is_none())
                {
                    candidate = Some(layout.raw_char_len);
                }
                if let Some(col) = candidate {
                    return self.doc.line_col_to_char(l, col);
                }
            }
            let next = self.walk(target, 1, up);
            if next == target {
                return self.doc.line_col_to_char(line, col);
            }
            target = next;
        }
    }
    pub(crate) fn scroll_visual_rows(&mut self, n: usize, up: bool) {
        self.page.scroll.mouse_click();
        (self.scroll_top, self.scroll_subrow) =
            self.walk((self.scroll_top, self.scroll_subrow), n, up);
    }
    pub(crate) fn mouse_scroll(&mut self, line: usize) {
        self.clicks = Default::default();
        self.page.scroll.mouse_click();
        self.scroll_top = line;
        self.scroll_subrow = 0;
    }
    pub(super) fn follow_page(&mut self, width: u16, mono: bool) {
        if !self.page.enabled || width == 0 {
            return;
        }
        let hidden = Some(!mono && self.page.special != Default::default());
        let version = self.doc.version();
        if self.page.version != version
            || self.page.width != width
            || self.layout_cache.page_marks != hidden
        {
            self.page.geometry.invalidate_all();
            self.page.version = version;
            self.page.width = width;
            self.layout_cache.page_marks = hidden;
        }
        self.scroll_top = self.scroll_top.min(
            self.projection
                .total_rows(self.doc.len_lines())
                .saturating_sub(1),
        );
        self.scroll_subrow = self.scroll_subrow.min(self.count(self.scroll_top) - 1);
        if self.page.scroll.suppress_scroll_until_key {
            return;
        }
        let (line, col) = self.doc.line_col(self.selections.primary().head);
        let (sub, x) = self.geometry(line).raw_to_visual(col);
        if self.wrap_mode == WrapMode::None {
            self.scroll_left = scroll::follow_x(
                self.scroll_left.into(),
                x.into(),
                width.into(),
                self.page.prefs.scroll_off_h.into(),
            )
            .min(u16::MAX as usize) as u16;
        }
        // Only inspect a viewport on either side of the caret, even after a jump.
        let h = self.page_size.max(1);
        let caret = (
            self.projection.doc_line_to_vrow(self.doc.len_lines(), line),
            sub,
        );
        let top = (self.scroll_top, self.scroll_subrow);
        let first = self.walk(caret, h, true);
        let mut pos = first;
        let mut distance = 0;
        let mut start = None;
        while pos != caret {
            if pos == top {
                start = Some(distance)
            }
            let next = self.walk(pos, 1, false);
            if next == pos {
                break;
            }
            pos = next;
            distance += 1;
        }
        let start = start.unwrap_or(if top < first { 0 } else { distance });
        let n = self.page.prefs.scroll_off.into();
        let next = self.page.scroll.follow(start, distance, h, distance + h, n);
        (self.scroll_top, self.scroll_subrow) = self.walk(caret, distance - next, true);
    }
}

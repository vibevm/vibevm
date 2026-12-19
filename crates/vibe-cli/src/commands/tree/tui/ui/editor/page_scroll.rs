#![deny(unsafe_code)]
use super::super::editor_chrome::scroll;
use super::{TextEditorWidget, WrapMode, wrap::LaidOutLine};
use ratatui_core::style::Style;
type Row = (usize, usize);
impl TextEditorWidget {
    pub(crate) fn resume_follow(&mut self) {
        self.page.scroll.key();
    }
    // Source syntax and search decorations affect ink, never cell geometry.
    fn geometry(&mut self, line: usize) -> &LaidOutLine {
        if self.page.version != self.doc.version() {
            self.page.geometry.invalidate_all();
            self.page.version = self.doc.version();
        }
        self.page.geometry.page_marks = self.layout_cache.page_marks;
        self.page.geometry.get_or_layout(
            self.doc.rope(),
            line,
            &[],
            self.reveal_policy,
            &[],
            self.wrap_mode,
            self.page.width,
            self.tab_width,
            Style::new(),
        )
    }
    fn count(&mut self, line: usize) -> usize {
        if self.wrap_mode == WrapMode::None {
            1
        } else {
            self.geometry(line).rows.len()
        }
    }
    fn walk(&mut self, (mut line, mut sub): Row, mut n: usize, up: bool) -> Row {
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
                if n + sub < count {
                    return (line, n + sub);
                }
                if line + 1 == self.doc.len_lines() {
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
        let (l, s) = self.walk((line, r), n, up);
        if page {
            (self.scroll_top, self.scroll_subrow) =
                self.walk((self.scroll_top, self.scroll_subrow), n, up);
        }
        let layout = self.geometry(l);
        let row = &layout.rows[s];
        let x = if s + 1 < layout.rows.len() {
            x.min(row.width.saturating_sub(1))
        } else {
            x
        };
        let c = layout.visual_to_raw(s, x);
        self.doc.line_col_to_char(l, c)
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
        self.scroll_top = self.scroll_top.min(self.doc.len_lines() - 1);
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
        let caret = (line, sub);
        let top = (self.scroll_top, self.scroll_subrow);
        let first = self.walk(caret, h, true);
        let mut pos = first;
        let mut distance = 0;
        let mut start = None;
        while pos != caret {
            if pos == top {
                start = Some(distance)
            }
            pos = self.walk(pos, 1, false);
            distance += 1;
        }
        let start = start.unwrap_or(if top < first { 0 } else { distance });
        let n = self.page.prefs.scroll_off.into();
        let next = self.page.scroll.follow(start, distance, h, distance + h, n);
        (self.scroll_top, self.scroll_subrow) = self.walk(caret, distance - next, true);
    }
}

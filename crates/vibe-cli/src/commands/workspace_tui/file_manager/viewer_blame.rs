#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::{theme::Tier, ui::diff::blame::format_blame_cell};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

impl Viewer {
    pub fn blame_path(&self) -> Option<&Path> {
        self.backing.as_ref().map(|(path, _)| path.as_path())
    }
    pub fn toggle_blame(&mut self) {
        if self.prompt.is_some() {
            return;
        }
        if self.blame_enabled {
            self.reset_blame();
            return;
        }
        if self.hex_mode || self.binary || !self.blame_eligible {
            self.blame_notice = Some("unavailable".into());
            return;
        }
        self.blame_notice = None;
        self.blame_enabled = true;
        self.blame_request_pending = true;
    }
    pub(super) fn reset_blame(&mut self) {
        self.blame_enabled = false;
        self.blame_request_pending = false;
        self.blame_loading = false;
        self.blame_detail_pending = None;
        self.blame_notice = None;
        self.blame_rows.clear();
    }
    pub(super) fn disable_binary_blame(&mut self) {
        self.binary = true;
        self.blame_eligible = false;
        self.reset_blame();
    }
    pub(super) fn blame_status(&self, l: UiLang) -> Option<&str> {
        match self.blame_notice.as_deref() {
            Some("unavailable") => Some(l.tr(
                "Blame requires an identified text file",
                "Для авторства нужен текстовый файл с известным источником",
            )),
            other => other,
        }
    }
    pub(super) fn request_blame_detail(&mut self, n: usize) {
        if self.blame_enabled
            && self.prompt.is_none()
            && self
                .blame_rows
                .get(n.saturating_sub(1))
                .is_some_and(Option::is_some)
        {
            self.blame_detail_pending = Some(n);
        }
    }
    pub fn click_blame(&mut self, a: Rect, x: u16, y: u16) -> bool {
        if !self.blame_enabled
            || self.prompt.is_some()
            || !a.contains((x, y).into())
            || x - a.x >= self.annotation_width(a.width)
        {
            return false;
        }
        let mut hit = None;
        self.visual_rows(a, |row, n, first, _, _| {
            if first && y == row {
                hit = Some(n)
            }
        });
        if let Some(n) = hit {
            self.request_blame_detail(n);
            return true;
        }
        false
    }
    pub fn blame_anchor(&self, line: usize) -> (u16, u16) {
        let a = self.blame_area.get();
        let mut y = a.y;
        self.visual_rows(a, |row, n, first, _, _| {
            if first && n == line {
                y = row;
            }
        });
        (a.x + self.annotation_width(a.width) + 1, y)
    }
    fn annotation_width(&self, width: u16) -> u16 {
        match width.saturating_sub(if self.lines { 7 } else { 0 }) {
            64.. => 20,
            12.. => 10,
            _ => 0,
        }
    }
    // Keep wrapping a projection only: neither search coordinates nor byte
    // offsets in the source window are visual row numbers.
    fn visual_rows(
        &self,
        a: Rect,
        mut emit: impl FnMut(u16, usize, bool, &str, std::ops::Range<usize>),
    ) {
        let col = self.annotation_width(a.width);
        let body = a
            .width
            .saturating_sub(col + u16::from(col > 0) + if self.lines { 7 } else { 0 })
            as usize;
        if body == 0 {
            return;
        }
        let mut y = a.y + 1;
        let bottom = a.bottom().saturating_sub(1);
        let Some(&start) = self.line_starts.get(self.scroll as usize) else {
            return;
        };
        'lines: for (i, s) in self.text[start..].lines().enumerate() {
            if y >= bottom {
                break;
            }
            let n = (self.first + self.scroll as u64) as usize + i;
            let (mut begin, mut used) = (0, 0);
            for (j, g) in s.grapheme_indices(true) {
                if used + g.width() > body {
                    emit(y, n, begin == 0, s, begin..j);
                    y += 1;
                    if y >= bottom {
                        return;
                    }
                    if !self.wrap {
                        continue 'lines;
                    }
                    begin = j;
                    used = 0;
                }
                used += g.width();
            }
            {
                emit(y, n, begin == 0, s, begin..s.len());
                y += 1;
            }
        }
    }
    pub(super) fn paint_blame_body(&self, a: Rect, b: &mut Buffer, t: &Theme) {
        let width = self.annotation_width(a.width);
        let numbers = a.x + width + u16::from(width > 0);
        let body = numbers + if self.lines { 7 } else { 0 };
        let mut matches = Vec::new();
        self.visual_rows(a, |y, n, first, s, r| {
            if first {
                matches.clear();
                if !self.query.is_empty() {
                    matches.extend(s.match_indices(&self.query).map(|(j, m)| j..j + m.len()));
                }
                if width > 0
                    && let Some(Some(row)) = self.blame_rows.get(n - 1)
                {
                    b.set_stringn(
                        a.x,
                        y,
                        format_blame_cell(row, width, t.tier() == Tier::T0),
                        width as usize,
                        row.style(t),
                    );
                }
                if self.lines {
                    b.set_stringn(numbers, y, format!("{n:6} "), 7, t.editor_gutter());
                }
            }
            b.set_stringn(
                body,
                y,
                &s[r.clone()],
                (a.right() - body) as usize,
                t.panel(),
            );
            for m in matches[matches.partition_point(|m| m.end <= r.start)..]
                .iter()
                .take_while(|m| m.start < r.end)
            {
                let left = m.start.max(r.start);
                let x = body + s[r.start..left].width() as u16;
                let w = s[left..m.end.min(r.end)].width() as u16;
                if x < a.right() {
                    b.set_style(Rect::new(x, y, w.min(a.right() - x), 1), t.selection());
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::tree::tui::theme::PaletteName;
    use ratatui_crossterm::crossterm::event::KeyModifiers;
    fn press(v: &mut Viewer, k: K) {
        v.handle_key(KeyEvent::new(k, KeyModifiers::NONE));
    }
    #[test]
    fn viewer_blame_prompt_and_source_guards() {
        let mut v = Viewer::from_bytes("bytes".into(), b"text".to_vec());
        press(&mut v, K::Char('b'));
        assert!(!v.blame_enabled && v.blame_status(UiLang::Ru).is_some());
        v.blame_eligible = true;
        press(&mut v, K::F(7));
        press(&mut v, K::Char('b'));
        assert_eq!(v.prompt.as_ref().unwrap().1, "b");
        assert!(!v.blame_enabled);
        press(&mut v, K::Esc);
        press(&mut v, K::Char('b'));
        assert!(v.blame_request_pending);
        press(&mut v, K::F(4));
        press(&mut v, K::Char('b'));
        assert!(!v.blame_enabled && !v.blame_request_pending);
        let mut binary = Viewer::from_bytes("binary".into(), vec![0, 1]);
        press(&mut binary, K::F(4));
        binary.blame_eligible = true;
        binary.toggle_blame();
        assert!(!binary.blame_enabled);
    }
    #[test]
    fn viewer_blame_wrap_preserves_search_and_positions() {
        let mut v = Viewer::from_bytes("text".into(), b"abcdeXYZ\nnext".to_vec());
        v.blame_eligible = true;
        v.toggle_blame();
        v.wrap = true;
        v.lines = true;
        v.query = "eX".into();
        v.blame_rows = vec![
            Some(BlameGutterRow {
                date: "01.01.26".into(),
                ..Default::default()
            });
            2
        ];
        let t = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
        let a = Rect::new(0, 0, 23, 6);
        let mut b = Buffer::empty(a);
        let before = v.pos();
        v.paint_blame_body(a, &mut b, &t);
        assert_eq!(v.pos(), before);
        assert_eq!(b[(0, 1)].symbol(), "0");
        assert!((0..18).all(|x| b[(x, 2)].symbol() == " "));
        assert_eq!(b[(18, 2)].symbol(), "X");
        assert_eq!(Some(b[(18, 2)].bg), t.selection().bg);
        assert!(!v.click_blame(a, 0, 2));
        assert!(v.click_blame(a, 0, 3));
        assert_eq!(v.blame_detail_pending, Some(2));
        press(&mut v, K::Enter);
        assert_eq!(v.blame_detail_pending, Some(1));
    }
}

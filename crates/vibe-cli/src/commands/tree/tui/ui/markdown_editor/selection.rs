use super::{EditorOutcome, MarkdownEditor, Pos, PreviewMode, editing::byte_at};
use base64::{Engine, engine::general_purpose::STANDARD};
use std::ops::Range;
impl MarkdownEditor {
    pub(super) fn anchor(&mut self, extend: bool) {
        if extend {
            self.selection_anchor
                .get_or_insert((self.cursor_row, self.cursor_col));
        } else {
            self.selection_anchor = None;
        }
    }
    pub(super) fn begin_move(&mut self, extend: bool) {
        self.desired_visual_x = None;
        self.anchor(extend);
    }
    pub(super) fn selection(&self) -> Option<Range<Pos>> {
        let a = self.selection_anchor?;
        let b = (self.cursor_row, self.cursor_col);
        (a != b).then_some(a.min(b)..a.max(b))
    }
    pub(super) fn remove_selection(&mut self) -> bool {
        let Some(range) = self.selection() else {
            return false;
        };
        let (r, c) = range.start;
        let (s, d) = range.end;
        let tail = self.lines[s][byte_at(&self.lines[s], d)..].to_owned();
        let line = &mut self.lines[r];
        line.truncate(byte_at(line, c));
        line.push_str(&tail);
        self.lines.drain(r + 1..=s);
        (self.cursor_row, self.cursor_col) = (r, c);
        self.selection_anchor = None;
        true
    }
    #[allow(dead_code)]
    pub fn take_osc52_sequence(&mut self) -> Option<String> {
        self.osc52_outbox.take()
    }
    pub(super) fn clipboard_key(&mut self, command: Option<char>) -> bool {
        if command == Some('v') && !self.clipboard.is_empty() {
            self.handle_paste(&self.clipboard.clone());
            return true;
        }
        let (Some('c' | 'x'), Some(range)) = (command, self.selection()) else {
            return false;
        };
        let (r, c) = range.start;
        let (s, d) = range.end;
        let mut lines: Vec<_> = self.lines[r..=s].iter().map(String::as_str).collect();
        lines[s - r] = &lines[s - r][..byte_at(lines[s - r], d)];
        lines[0] = &lines[0][byte_at(lines[0], c)..];
        self.clipboard = lines.join("\n");
        self.osc52_outbox = (self.clipboard.len() <= 49146)
            .then(|| format!("\x1b]52;c;{}\x07", STANDARD.encode(&self.clipboard)));
        if command == Some('x') {
            self.splice_text("");
        }
        true
    }
    pub fn handle_paste(&mut self, raw: &str) -> EditorOutcome {
        if self.mode != PreviewMode::Reading && !self.search.open {
            let raw = &raw[..raw.floor_char_boundary(256 * 1024)];
            let mut text = raw
                .replace("\r\n", "\n")
                .replace('\r', "\n")
                .replace('\t', "  ");
            text.retain(|c| c == '\n' || !c.is_control());
            text.truncate(text.floor_char_boundary(256 * 1024));
            if !text.is_empty() {
                self.splice_text(&text);
            }
        }
        EditorOutcome::Keep
    }
    pub(super) fn splice_text(&mut self, text: &str) {
        self.remember(self.snapshot());
        self.remove_selection();
        let r = self.cursor_row;
        let line = &mut self.lines[r];
        let tail = line.split_off(byte_at(line, self.cursor_col));
        let mut parts = text.split('\n');
        line.push_str(parts.next().unwrap_or_default());
        self.lines.splice(r + 1..r + 1, parts.map(String::from));
        self.cursor_row += text.matches('\n').count();
        let last = &mut self.lines[self.cursor_row];
        self.cursor_col = last.chars().count();
        last.push_str(&tail);
        self.mouse_scrolled = false;
        self.text_changed();
        self.ensure_visible();
    }
}

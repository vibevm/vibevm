#![deny(unsafe_code)]
use super::{EditorOutcome, MarkdownEditor, Pos, PreviewMode};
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
    pub(crate) fn edit_range(&self) -> Range<usize> {
        let caret = (self.cursor_row, self.cursor_col);
        let range = self.selection().unwrap_or(caret..caret);
        self.offset(range.start)..self.offset(range.end)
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
        self.clipboard = self
            .doc
            .rope()
            .slice(self.offset(range.start)..self.offset(range.end))
            .to_string();
        self.publish_clipboard();
        if command == Some('x') {
            self.splice_text("");
        }
        true
    }
    pub(super) fn publish_clipboard(&mut self) {
        self.osc52_outbox = (self.clipboard.len() <= 49146)
            .then(|| format!("\x1b]52;c;{}\x07", STANDARD.encode(&self.clipboard)));
    }
    pub fn handle_paste(&mut self, raw: &str) -> EditorOutcome {
        if self.mode != PreviewMode::Reading && !self.search.open {
            if raw.len() > 65536 {
                self.paste_plain(raw);
                return EditorOutcome::Keep;
            }
            let mut text = raw
                .replace("\r\n", "\n")
                .replace('\r', "\n")
                .replace('\t', "  ");
            text.retain(|c| c == '\n' || !c.is_control());

            if !text.is_empty() {
                let range = self.edit_range();
                let label = (!range.is_empty()
                    && ["https://", "http://"].iter().any(|prefix| {
                        text.strip_prefix(prefix)
                            .is_some_and(|host| !host.is_empty())
                    })
                    && !text.contains(char::is_whitespace))
                .then(|| self.doc.rope().slice(range.clone()).to_string());
                self.splice_text(&text);
                if let Some(label) = label {
                    self.selection_anchor = Some(self.doc.line_col(range.start));
                    self.splice_text(&format!("[{label}]({text})"));
                }
            }
        }
        EditorOutcome::Keep
    }
    pub(super) fn splice_text(&mut self, text: &str) {
        if self.type_in_gap(text) {
            self.ensure_visible();
            return;
        }
        let range = self.edit_range();
        let end = range.start + text.chars().count();
        self.apply_doc_edit(range, text);
        (self.cursor_row, self.cursor_col) = self.doc.line_col(end);
        self.ensure_visible();
    }
}

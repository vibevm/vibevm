#![deny(unsafe_code)]
use super::{MarkdownEditor, PreviewMode};
use ratatui_crossterm::crossterm::event::KeyCode;

pub(super) fn byte_at(text: &str, col: usize) -> usize {
    text.char_indices().nth(col).map_or(text.len(), |(i, _)| i)
}

/// The prefix and its next-line continuation, retaining indentation.
pub(super) fn marker(line: &str) -> Option<(usize, String)> {
    let body = line.trim_start_matches(' ');
    let indent = line.len() - body.len();
    let padding = &line[..indent];
    for prefix in [
        "- [ ] ", "- [x] ", "- [X] ", "**> ", ">! ", "- ", "* ", "+ ", "> ",
    ] {
        if body.starts_with(prefix) {
            let next = match prefix {
                "- [x] " | "- [X] " => "- [ ] ",
                _ => prefix,
            };
            return Some((indent + prefix.len(), format!("{padding}{next}")));
        }
    }
    let digits = body.bytes().take_while(u8::is_ascii_digit).count();
    if digits > 0 && body[digits..].starts_with(". ") {
        let number = body[..digits].parse::<u64>().ok()?.checked_add(1)?;
        return Some((indent + digits + 2, format!("{padding}{number}. ")));
    }
    None
}

impl MarkdownEditor {
    pub(super) fn clamp_cursor(&mut self) {
        self.cursor_row = self.cursor_row.min(self.line_count() - 1);
        self.cursor_col = self.cursor_col.min(
            self.offset((self.cursor_row, usize::MAX)) - self.doc.line_to_char(self.cursor_row),
        );
    }

    pub(super) fn insert(&mut self, text: &str) {
        self.splice_text(text);
    }

    // Only the Live page projects a run into one editable row. The outline
    // excludes fenced code; edge blanks have no pair of blocks to join.
    fn live_gap(&self) -> Option<std::ops::Range<usize>> {
        if !self.is_page_mode()
            || self.mode != PreviewMode::Live
            || self.selection().is_some()
            || !self.line_text(self.cursor_row).trim().is_empty()
        {
            return None;
        }
        let runs = &self.document_outline().blanks;
        let run = runs.get(runs.partition_point(|r| r.end <= self.cursor_row))?;
        (run.contains(&self.cursor_row) && run.start > 0 && run.end < self.line_count())
            .then(|| run.clone())
    }

    pub(super) fn type_in_gap(&mut self, text: &str) -> bool {
        if text.trim().is_empty() {
            return false;
        }
        let Some(run) = self.live_gap() else {
            return false;
        };
        let at = self.offset((self.cursor_row, self.cursor_col));
        let before = if self.cursor_row == run.start {
            "\n"
        } else {
            ""
        };
        let after = if self.cursor_row + 1 == run.end {
            "\n"
        } else {
            ""
        };
        self.apply_doc_edit(at..at, &format!("{before}{text}{after}"));
        (self.cursor_row, self.cursor_col) =
            self.doc.line_col(at + before.len() + text.chars().count());
        true
    }

    fn remove_gap(&mut self, forward: bool) -> bool {
        let Some(run) = self.live_gap() else {
            return false;
        };
        let prev = run.start - 1;
        let next = run.end;
        let start = self.offset((prev, usize::MAX));
        let end = self.doc.line_to_char(next);
        let mut dest = if forward { end } else { start };
        if self.plain_paragraph(prev) && self.plain_paragraph(next) {
            let separator = if self.line_text(prev).ends_with(char::is_whitespace)
                || self.line_text(next).starts_with(char::is_whitespace)
            {
                ""
            } else {
                " "
            };
            self.apply_doc_edit(start..end, separator);
            dest = start;
        }
        (self.cursor_row, self.cursor_col) = self.doc.line_col(dest);
        true
    }

    // The marker survives only until the next edit, replay or save, so the
    // latest undo entry is exactly the Enter that opened this empty row.
    pub(super) fn leave_transient(&mut self) {
        let Some(row) = self.transient_row else {
            return;
        };
        if row == self.cursor_row {
            return;
        }
        let dest = (
            self.cursor_row - usize::from(self.cursor_row > row),
            self.cursor_col,
        );
        let anchor = self.selection_anchor.map(|(r, c)| {
            if r == row {
                (row - 1, self.line_text(row - 1).chars().count())
            } else {
                (r - usize::from(r > row), c)
            }
        });
        self.undo();
        (self.cursor_row, self.cursor_col) = dest;
        self.selection_anchor = anchor;
        self.clamp_cursor();
    }

    pub(super) fn replace_line(&mut self, text: &str) {
        let start = self.doc.line_to_char(self.cursor_row);
        let end = self.offset((self.cursor_row, usize::MAX));
        self.apply_doc_edit(start..end, text);
    }

    pub(super) fn duplicate_line(&mut self) {
        let end = self.offset((self.cursor_row, usize::MAX));
        let copy = format!("\n{}", self.line_text(self.cursor_row));
        self.apply_doc_edit(end..end, &copy);
        self.begin_move(false);
        self.cursor_row += 1;
        self.ensure_visible();
    }

    pub(super) fn newline(&mut self) {
        let range = self.edit_range();
        let (row, _) = self.doc.line_col(range.start);
        let start = self.doc.line_to_char(row);
        let end = self.offset((self.doc.char_to_line(range.end), usize::MAX));
        // Compute continuation on the joined line, but apply only one edit.
        let mut line = self.doc.rope().slice(start..range.start).to_string();
        let split = line.len();
        line.push_str(&self.doc.rope().slice(range.end..end).to_string());
        if self.numbered_enter(row, &line, split) {
            return;
        }
        let continuation = marker(&line);
        if let Some((prefix, _)) = &continuation
            && line[*prefix..].trim().is_empty()
            && split >= *prefix
        {
            self.apply_doc_edit(start..end, "");
            (self.cursor_row, self.cursor_col) = (row, 0);
            self.ensure_visible();
            return;
        }
        let prefix = continuation
            .filter(|(length, _)| split >= *length)
            .map_or_else(String::new, |(_, next)| next);
        let transient = self.is_page_mode()
            && self.mode == PreviewMode::Live
            && self.page.prefs.spacing() == 0
            && range.is_empty()
            && range.start == end
            && prefix.is_empty()
            && self.fences.block(row).is_none();
        self.splice_text(&format!("\n{prefix}"));
        if transient {
            self.transient_row = Some(self.cursor_row);
        }
    }

    pub(super) fn backspace(&mut self) {
        // Live hides structural separators. Crossing one is navigation, not
        // deletion of a newline that the user cannot see.
        if self.cursor_col == 0
            && self.cursor_row > 0
            && self.is_page_mode()
            && self.mode == PreviewMode::Live
            && !self.line_text(self.cursor_row).trim().is_empty()
            && self
                .fences
                .block(self.cursor_row)
                .is_none_or(|b| b.start == self.cursor_row)
        {
            let runs = &self.document_outline().blanks;
            let before = runs
                .get(runs.partition_point(|r| r.end < self.cursor_row))
                .filter(|r| r.end == self.cursor_row)
                .map_or(self.cursor_row, |r| r.start);
            if let Some(prev) = before.checked_sub(1)
                && !(self.plain_paragraph(prev) && self.plain_paragraph(self.cursor_row))
            {
                self.cursor_row = prev;
                self.cursor_col = self.line_text(prev).chars().count();
                return;
            }
        }
        if self.remove_gap(false) {
            return;
        }
        let at = self.offset((self.cursor_row, self.cursor_col));
        if at > 0 {
            self.apply_doc_edit(at - 1..at, "");
            (self.cursor_row, self.cursor_col) = self.doc.line_col(at - 1);
        }
    }

    pub(super) fn delete(&mut self) {
        if self.remove_gap(true) {
            return;
        }
        let at = self.offset((self.cursor_row, self.cursor_col));
        if at < self.doc.len_chars() {
            self.apply_doc_edit(at..at + 1, "");
        }
    }

    pub(super) fn navigate(&mut self, code: KeyCode) {
        let len =
            self.offset((self.cursor_row, usize::MAX)) - self.doc.line_to_char(self.cursor_row);
        match code {
            KeyCode::Left if self.cursor_col > 0 => self.cursor_col -= 1,
            KeyCode::Left if self.cursor_row > 0 => {
                self.cursor_row -= 1;
                self.cursor_col = self.offset((self.cursor_row, usize::MAX))
                    - self.doc.line_to_char(self.cursor_row);
            }
            KeyCode::Right if self.cursor_col < len => self.cursor_col += 1,
            KeyCode::Right if self.cursor_row + 1 < self.line_count() => {
                self.cursor_row += 1;
                self.cursor_col = 0;
            }
            KeyCode::Up | KeyCode::Down => self.vertical(code == KeyCode::Down, 1),
            KeyCode::PageUp | KeyCode::PageDown => {
                self.vertical(code == KeyCode::PageDown, self.page_step())
            }
            KeyCode::Home => self.cursor_col = 0,
            KeyCode::End => self.cursor_col = len,
            _ => {}
        }
        self.cursor_col = self.cursor_col.min(
            self.offset((self.cursor_row, usize::MAX)) - self.doc.line_to_char(self.cursor_row),
        );
    }

    pub(super) fn word_jump(&mut self, forward: bool) {
        let chars: Vec<char> = self.line_text(self.cursor_row).chars().collect();
        if forward {
            if self.cursor_col == chars.len() {
                self.navigate(KeyCode::Right);
                return;
            }
            while self.cursor_col < chars.len() && !chars[self.cursor_col].is_whitespace() {
                self.cursor_col += 1;
            }
            while self.cursor_col < chars.len() && chars[self.cursor_col].is_whitespace() {
                self.cursor_col += 1;
            }
        } else {
            if self.cursor_col == 0 {
                self.navigate(KeyCode::Left);
                return;
            }
            while self.cursor_col > 0 && chars[self.cursor_col - 1].is_whitespace() {
                self.cursor_col -= 1;
            }
            while self.cursor_col > 0 && !chars[self.cursor_col - 1].is_whitespace() {
                self.cursor_col -= 1;
            }
        }
    }

    pub(super) fn wrap_word(&mut self, delimiter: &str, placeholder: &str) {
        if let Some(sel) = self.selection() {
            let start = self.offset(sel.start);
            let end = self.offset(sel.end);
            let rope = self.doc.rope();
            let selected = rope.slice(start..end).to_string();
            let width = delimiter.chars().count();
            let cursor = if selected.len() >= 2 * delimiter.len()
                && selected.starts_with(delimiter)
                && selected.ends_with(delimiter)
            {
                self.apply_doc_edit(
                    start..end,
                    &selected[delimiter.len()..selected.len() - delimiter.len()],
                );
                end - 2 * width
            } else if start >= width
                && end + width <= rope.len_chars()
                && rope.slice(start - width..start) == delimiter
                && rope.slice(end..end + width) == delimiter
            {
                self.apply_doc_edit(start - width..end + width, &selected);
                end - width
            } else {
                self.apply_doc_edit(start..end, &format!("{delimiter}{selected}{delimiter}"));
                end + width
            };
            (self.cursor_row, self.cursor_col) = self.doc.line_col(cursor);
            return;
        }
        let line = &self.line_text(self.cursor_row);
        let chars: Vec<char> = line.chars().collect();
        let word_char = |c: char| c.is_alphanumeric() || c == '_';
        let mut start = self.cursor_col;
        let mut end = self.cursor_col;
        while start > 0 && word_char(chars[start - 1]) {
            start -= 1;
        }
        while end < chars.len() && word_char(chars[end]) {
            end += 1;
        }
        // Underline delimiters are word characters, so exclude them from the word.
        if delimiter == "__" {
            while start + 1 < end && chars[start..].starts_with(&['_', '_']) {
                start += 2;
            }
            while end >= start + 2 && chars[..end].ends_with(&['_', '_']) {
                end -= 2;
            }
        }
        let first = byte_at(line, start);
        let last = byte_at(line, end);
        let width = delimiter.len();
        if line[..first].ends_with(delimiter) && line[last..].starts_with(delimiter) {
            let base = self.doc.line_to_char(self.cursor_row);
            self.apply_doc_edit(base + start - width..base + end + width, &line[first..last]);
            self.cursor_col = start.saturating_sub(delimiter.chars().count());
            return;
        }
        let text = if start == end {
            placeholder.to_owned()
        } else {
            chars[start..end].iter().collect()
        };
        let base = self.doc.line_to_char(self.cursor_row);
        self.apply_doc_edit(
            base + start..base + end,
            &format!("{delimiter}{text}{delimiter}"),
        );
        self.cursor_col = start + delimiter.chars().count();
    }

    pub(super) fn insert_link(&mut self) {
        if let Some(sel) = self.selection() {
            let start = self.offset(sel.start);
            let end = self.offset(sel.end);
            let selected = self.doc.rope().slice(start..end).to_string();
            self.apply_doc_edit(start..end, &format!("[{selected}](https://)"));
            (self.cursor_row, self.cursor_col) = self.doc.line_col(end + "[](https://".len());
            return;
        }
        let line = &self.line_text(self.cursor_row);
        let chars: Vec<char> = line.chars().collect();
        let mut start = self.cursor_col;
        let mut end = self.cursor_col;
        while start > 0 && chars[start - 1].is_alphanumeric() {
            start -= 1;
        }
        while end < chars.len() && chars[end].is_alphanumeric() {
            end += 1;
        }
        let label = if start == end {
            "text".to_owned()
        } else {
            chars[start..end].iter().collect()
        };
        let base = self.doc.line_to_char(self.cursor_row);
        self.apply_doc_edit(base + start..base + end, &format!("[{label}](https://)"));
        self.cursor_col = start + 1;
    }

    pub(super) fn cycle_quote(&mut self) {
        let text = self.line_text(self.cursor_row);
        let line = text.trim_start_matches(' ');
        let (existing, next) = if line.starts_with("**> ") {
            (4, "")
        } else if line.starts_with(">! ") {
            (3, "")
        } else if line.starts_with("> ") {
            (2, ">! ")
        } else {
            (0, "> ")
        };
        self.replace_marker(text.len() - line.len(), existing, next);
    }

    pub(super) fn cycle_heading(&mut self) {
        let text = self.line_text(self.cursor_row);
        let line = text.trim_start_matches(' ');
        let hashes = line.bytes().take_while(|byte| *byte == b'#').count();
        let existing = if (1..=3).contains(&hashes) && line[hashes..].starts_with(' ') {
            hashes + 1
        } else {
            0
        };
        let next = match existing {
            2 => "## ",
            3 => "### ",
            4 => "",
            _ => "# ",
        };
        self.replace_marker(text.len() - line.len(), existing, next);
    }

    fn replace_marker(&mut self, indent: usize, existing: usize, next: &str) {
        let start = self.doc.line_to_char(self.cursor_row) + indent;
        self.apply_doc_edit(start..start + existing, next);
        if self.cursor_col >= indent {
            self.cursor_col =
                indent + next.len() + self.cursor_col.saturating_sub(indent + existing);
        }
    }
}

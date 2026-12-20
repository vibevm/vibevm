#![deny(unsafe_code)]
use super::super::editor_chrome::{contribution::WrapPolicy, wrap_rules::next_row};
use super::{
    KeyCode, KeyEvent, KeyModifiers, MarkdownEditor, Pos, PreviewMode, editing::marker,
    section_ops::heading,
};
use std::ops::Range;

impl MarkdownEditor {
    pub(super) fn word_key(&mut self, key: KeyEvent) -> bool {
        let action = match (key.modifiers, key.code) {
            (KeyModifiers::CONTROL, KeyCode::Char('a' | 'A')) => "select.all",
            (KeyModifiers::ALT, KeyCode::Char('x' | 'X')) => "task.toggle",
            (KeyModifiers::ALT, KeyCode::Char(c @ '1'..='6')) => {
                ["one", "two", "three", "four", "five", "six"][c as usize - '1' as usize]
            }
            (KeyModifiers::SHIFT, KeyCode::Enter) => "insert.linebreak",
            (KeyModifiers::NONE, KeyCode::Tab) if self.can_indent() => "indent",
            (_, KeyCode::BackTab) | (KeyModifiers::SHIFT, KeyCode::Tab) => "outdent",
            (m, k) if m == KeyModifiers::ALT | KeyModifiers::SHIFT => match k {
                KeyCode::Left => "section.promote",
                KeyCode::Right => "section.demote",
                KeyCode::Up => "section.move.up",
                KeyCode::Down => "section.move.down",
                _ => return false,
            },
            _ => return false,
        };
        self.execute_action(action);
        true
    }
    pub(crate) fn execute_action(&mut self, action_id: &str) -> bool {
        let id = action_id
            .strip_prefix("vibe.markdown.editor/")
            .unwrap_or(action_id);
        if self.mode == PreviewMode::Reading || self.search.open {
            return false;
        }
        match id {
            "select.all" => {
                self.selection_anchor = Some((0, 0));
                (self.cursor_row, self.cursor_col) = self.doc.line_col(self.doc.len_chars());
            }
            "clear.formatting" => return self.clear_formatting(),
            "task.toggle" | "list.bullet" | "list.task" | "list.numbered" => {
                return self.list_action(id, 0);
            }
            "indent" => return self.apply_ruler_list_indent(2),
            "outdent" => return self.apply_ruler_list_indent(-2),
            "style.normal" | "one" | "two" | "three" | "four" | "five" | "six" => {
                let level = ["style.normal", "one", "two", "three", "four", "five", "six"]
                    .iter()
                    .position(|&n| n == id)
                    .unwrap_or_default();
                let line = self.line_text(self.cursor_row);
                let body = line.trim_start_matches(' ');
                let pad = line.len() - body.len();
                let content = if let Some(n) = heading(&line) {
                    body[n..].trim_start()
                } else {
                    body
                };
                let prefix = if level == 0 {
                    String::new()
                } else {
                    format!("{} ", "#".repeat(level))
                };
                self.replace_line(&format!("{}{prefix}{content}", &line[..pad]));
                self.cursor_col = pad + prefix.len();
            }
            "insert.hr" => self.insert_block("---", 3),
            "insert.table" => return self.insert_table(2, 2),
            "insert.codeblock" => self.insert_block("```\n\n```", 4),
            "insert.html.comment" => {
                self.splice_text("<!--  -->");
                self.cursor_col -= 4;
            }
            "insert.symbol" => self.splice_text("—"),
            "insert.date" => self.splice_text(&chrono::Utc::now().format("%Y-%m-%d").to_string()),
            "insert.linebreak" => self.splice_text("\\\n"),
            "paragraph.reflow" => return self.reflow(),
            _ if id.starts_with("section.") => return self.section_action(id),
            _ if id.starts_with("table.") => return self.table_action(id, None),
            _ => return self.context_action(id),
        }
        self.ensure_visible();
        true
    }
    pub(crate) fn insert_symbol(&mut self, symbol: &str) -> bool {
        if self.mode == PreviewMode::Reading
            || !matches!(symbol, "—" | "–" | "«»" | "…" | "\u{a0}" | "§" | "№")
        {
            return false;
        }
        self.splice_text(symbol);
        true
    }
    pub(super) fn insert_block(&mut self, block: &str, inside: usize) {
        let range = self.edit_range();
        let prefix = if self.doc.line_col(range.start).1 > 0 {
            "\n"
        } else {
            ""
        };
        let suffix = if range.end < self.doc.len_chars() && self.doc.rope().char(range.end) != '\n'
        {
            "\n"
        } else {
            ""
        };
        let caret = range.start + prefix.len() + inside;
        self.apply_doc_edit(range, &format!("{prefix}{block}{suffix}"));
        (self.cursor_row, self.cursor_col) = self.doc.line_col(caret);
        self.ensure_visible();
    }
    pub(super) fn replace_rows(&mut self, rows: Range<usize>, text: &str, caret: Pos) {
        let range = self.doc.line_to_char(rows.start)..self.offset((rows.end - 1, usize::MAX));
        self.apply_doc_edit(range, text);
        (self.cursor_row, self.cursor_col) = caret;
        self.clamp_cursor();
        self.ensure_visible();
    }
    pub(super) fn word_range(&self) -> Range<usize> {
        let chars: Vec<_> = self.line_text(self.cursor_row).chars().collect();
        let word = |c: char| c.is_alphanumeric() || c == '_';
        let mut a = self.cursor_col;
        let mut b = a;
        while a > 0 && word(chars[a - 1]) {
            a -= 1;
        }
        while b < chars.len() && word(chars[b]) {
            b += 1;
        }
        a..b
    }
    fn clear_formatting(&mut self) -> bool {
        let mut range = self.edit_range();
        if range.is_empty() {
            let w = self.word_range();
            let start = self.doc.line_to_char(self.cursor_row);
            range = start + w.start..start + w.end;
        }
        let rope = self.doc.rope();
        let tokens = ["**", "__", "~~", "||", "*", "`"];
        while let Some(token) = tokens.iter().find(|&&token| {
            let n = token.len();
            range.start >= n
                && range.end + n <= rope.len_chars()
                && rope.slice(range.start - n..range.start) == token
                && rope.slice(range.end..range.end + n) == token
        }) {
            range.start -= token.len();
            range.end += token.len();
        }
        let mut plain = rope.slice(range.clone()).to_string();
        for token in tokens {
            let mut start = 0;
            while let Some(left) = plain[start..].find(token).map(|p| start + p) {
                let a = left + token.len();
                let Some(right) = plain[a..].find(token).map(|p| a + p) else {
                    break;
                };
                if plain[a..right].starts_with(char::is_whitespace)
                    || plain[a..right].ends_with(char::is_whitespace)
                {
                    start = a;
                    continue;
                }
                plain.replace_range(right..right + token.len(), "");
                plain.replace_range(left..a, "");
                start = left;
            }
        }
        let end = range.start + plain.chars().count();
        self.apply_doc_edit(range, &plain);
        (self.cursor_row, self.cursor_col) = self.doc.line_col(end);
        self.ensure_visible();
        true
    }
    pub(super) fn prose_line(&self, row: usize) -> bool {
        let line = self.line_text(row);
        self.front_matter_end_line().is_none_or(|end| row > end)
            && !line.trim().is_empty()
            && self.fences.block(row).is_none()
            && marker(&line).is_none()
            && heading(&line).is_none()
            && !line.contains('|')
            && line.trim() != "---"
    }
    pub(super) fn paragraph(&self) -> Range<usize> {
        let mut rows = self.cursor_row..self.cursor_row + 1;
        if self.prose_line(self.cursor_row) {
            while rows.start > 0 && self.prose_line(rows.start - 1) {
                rows.start -= 1;
            }
            while rows.end < self.line_count() && self.prose_line(rows.end) {
                rows.end += 1;
            }
        }
        rows
    }
    fn reflow(&mut self) -> bool {
        if !self.prose_line(self.cursor_row) {
            return false;
        }
        let rows = self.paragraph();
        let mut out = Vec::new();
        let mut part = String::new();
        for i in rows.clone() {
            let line = self.line_text(i);
            let hard = if line.ends_with("  ") {
                "  "
            } else if line.ends_with('\\') {
                "\\"
            } else {
                ""
            };
            if !part.is_empty() {
                part.push(' ');
            }
            part.push_str(line[..line.len() - hard.len()].trim());
            if !hard.is_empty() || i + 1 == rows.end {
                let mut rest = part.as_str();
                while !rest.is_empty() {
                    let n = next_row(
                        rest,
                        self.column_width.max(1) as usize,
                        WrapPolicy::Prose,
                        false,
                    )
                    .end;
                    out.push(rest[..n].trim_end().to_owned());
                    rest = rest[n..].trim_start();
                }
                if let Some(last) = out.last_mut() {
                    last.push_str(hard);
                }
                part.clear();
            }
        }
        let caret = (rows.start, 0);
        self.replace_rows(rows, &out.join("\n"), caret);
        true
    }
}

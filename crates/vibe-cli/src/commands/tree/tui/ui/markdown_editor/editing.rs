use super::MarkdownEditor;
use ratatui_crossterm::crossterm::event::KeyCode;

pub(super) fn byte_at(text: &str, col: usize) -> usize {
    text.char_indices().nth(col).map_or(text.len(), |(i, _)| i)
}

/// The prefix and its next-line continuation, retaining indentation.
fn marker(line: &str) -> Option<(usize, String)> {
    let body = line.trim_start_matches(' ');
    let indent = line.len() - body.len();
    let padding = &line[..indent];
    for prefix in ["- [ ] ", "- [x] ", "- [X] ", ">! ", "- ", "* ", "> "] {
        if body.starts_with(prefix) {
            return Some((indent + prefix.len(), format!("{padding}{prefix}")));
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
        self.cursor_row = self.cursor_row.min(self.lines.len() - 1);
        self.cursor_col = self
            .cursor_col
            .min(self.lines[self.cursor_row].chars().count());
    }

    pub(super) fn insert(&mut self, text: &str) {
        let line = &mut self.lines[self.cursor_row];
        line.insert_str(byte_at(line, self.cursor_col), text);
        self.cursor_col += text.chars().count();
    }

    pub(super) fn newline(&mut self) {
        let row = self.cursor_row;
        let split = byte_at(&self.lines[row], self.cursor_col);
        let continuation = marker(&self.lines[row]);
        if let Some((prefix, _)) = &continuation
            && self.lines[row][*prefix..].trim().is_empty()
            && split >= *prefix
        {
            self.lines[row].clear();
            self.cursor_col = 0;
            return;
        }
        let tail = self.lines[row].split_off(split);
        let prefix = continuation
            .filter(|(length, _)| split >= *length)
            .map_or_else(String::new, |(_, next)| next);
        self.cursor_row += 1;
        self.cursor_col = prefix.chars().count();
        self.lines
            .insert(self.cursor_row, format!("{prefix}{tail}"));
    }

    pub(super) fn backspace(&mut self) {
        if self.cursor_col > 0 {
            let line = &mut self.lines[self.cursor_row];
            let end = byte_at(line, self.cursor_col);
            let start = byte_at(line, self.cursor_col - 1);
            line.replace_range(start..end, "");
            self.cursor_col -= 1;
        } else if self.cursor_row > 0 {
            let removed = self.lines.remove(self.cursor_row);
            self.cursor_row -= 1;
            self.cursor_col = self.lines[self.cursor_row].chars().count();
            self.lines[self.cursor_row].push_str(&removed);
        }
    }

    pub(super) fn delete(&mut self) {
        let row = self.cursor_row;
        let line = &mut self.lines[row];
        if self.cursor_col < line.chars().count() {
            let start = byte_at(line, self.cursor_col);
            let end = byte_at(line, self.cursor_col + 1);
            line.replace_range(start..end, "");
        } else if row + 1 < self.lines.len() {
            let next = self.lines.remove(row + 1);
            self.lines[row].push_str(&next);
        }
    }

    pub(super) fn navigate(&mut self, code: KeyCode) {
        let len = self.lines[self.cursor_row].chars().count();
        match code {
            KeyCode::Left if self.cursor_col > 0 => self.cursor_col -= 1,
            KeyCode::Left if self.cursor_row > 0 => {
                self.cursor_row -= 1;
                self.cursor_col = self.lines[self.cursor_row].chars().count();
            }
            KeyCode::Right if self.cursor_col < len => self.cursor_col += 1,
            KeyCode::Right if self.cursor_row + 1 < self.lines.len() => {
                self.cursor_row += 1;
                self.cursor_col = 0;
            }
            KeyCode::Up | KeyCode::Down => self.vertical(code == KeyCode::Down),
            KeyCode::PageUp => {
                self.cursor_row = self
                    .cursor_row
                    .saturating_sub(usize::from(self.viewport_height));
            }
            KeyCode::PageDown => {
                self.cursor_row = self
                    .cursor_row
                    .saturating_add(usize::from(self.viewport_height))
                    .min(self.lines.len() - 1);
            }
            KeyCode::Home => self.cursor_col = 0,
            KeyCode::End => self.cursor_col = len,
            _ => {}
        }
        self.cursor_col = self
            .cursor_col
            .min(self.lines[self.cursor_row].chars().count());
    }

    pub(super) fn word_jump(&mut self, forward: bool) {
        let chars: Vec<char> = self.lines[self.cursor_row].chars().collect();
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
        let line = &mut self.lines[self.cursor_row];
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
            line.replace_range(last..last + width, "");
            line.replace_range(first - width..first, "");
            self.cursor_col = start.saturating_sub(delimiter.chars().count());
            return;
        }
        let text = if start == end {
            placeholder.to_owned()
        } else {
            chars[start..end].iter().collect()
        };
        line.replace_range(first..last, &format!("{delimiter}{text}{delimiter}"));
        self.cursor_col = start + delimiter.chars().count();
    }

    pub(super) fn insert_link(&mut self) {
        let line = &mut self.lines[self.cursor_row];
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
        let range = byte_at(line, start)..byte_at(line, end);
        line.replace_range(range, &format!("[{label}](https://)"));
        self.cursor_col = start + 1;
    }

    pub(super) fn cycle_quote(&mut self) {
        let line = &mut self.lines[self.cursor_row];
        let (existing, next) = if line.starts_with(">! ") {
            (3, "")
        } else if line.starts_with("> ") {
            (2, ">! ")
        } else {
            (0, "> ")
        };
        line.replace_range(..existing, next);
        self.cursor_col = self.cursor_col.saturating_sub(existing) + next.len();
    }

    pub(super) fn cycle_heading(&mut self) {
        let line = &mut self.lines[self.cursor_row];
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
        line.replace_range(..existing, next);
        self.cursor_col = if self.cursor_col < existing {
            next.len()
        } else {
            self.cursor_col - existing + next.len()
        };
    }
    fn vertical(&mut self, down: bool) {
        use ratatui_core::text::Span;
        let w = self.viewport_width as usize;
        let width = if w >= 10 { w } else { usize::MAX };
        let slices = |text: &str| {
            let mut cells = Vec::new();
            let (mut y, mut x, mut col) = (0usize, 0, 0);
            for g in Span::raw(text).styled_graphemes(ratatui_core::style::Style::new()) {
                let size = Span::raw(g.symbol).width();
                if x + size > width {
                    y += 1;
                    x = 0;
                }
                cells.push((y, x, col));
                x += size;
                col += g.symbol.chars().count();
            }
            cells.push((y + x / width, x % width, col));
            cells
        };
        let mut row = self.cursor_row;
        let mut cells = slices(&self.lines[row]);
        let (y, x, _) = cells[cells.partition_point(|c| c.2 <= self.cursor_col) - 1];
        let goal = *self.desired_visual_x.get_or_insert(x);
        let mut target = if down { y + 1 } else { y.wrapping_sub(1) };
        if target > cells.last().map_or(0, |c| c.0) {
            row = if down { row + 1 } else { row.wrapping_sub(1) };
            let Some(line) = self.lines.get(row) else {
                return;
            };
            cells = slices(line);
            target = if down {
                0
            } else {
                cells.last().map_or(0, |c| c.0)
            };
        }
        self.cursor_row = row;
        self.cursor_col = cells
            .iter()
            .filter(|c| c.0 == target)
            .min_by_key(|c| c.1.abs_diff(goal))
            .map_or(0, |c| c.2);
    }
}

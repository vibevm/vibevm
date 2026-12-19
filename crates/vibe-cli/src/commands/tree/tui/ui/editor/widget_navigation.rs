#![deny(unsafe_code)]
use super::*;
impl TextEditorWidget {
    pub(super) fn adjacent(&self, pos: usize, left: bool) -> usize {
        let next = if left {
            pos.saturating_sub(1)
        } else {
            (pos + 1).min(self.doc.len_chars())
        };
        let rope = self.doc.rope();
        if self.doc.eol() == Eol::Mixed
            && next > 0
            && next < rope.len_chars()
            && rope.char(next - 1) == '\r'
            && rope.char(next) == '\n'
        {
            if left { next - 1 } else { next + 1 }
        } else {
            next
        }
    }
    pub(super) fn navigate(&mut self, cmd: EditorCommand) {
        use EditorCommand::*;
        let sel = self.selections.primary();
        let (line, col) = self.doc.line_col(sel.head);
        let len = self.doc.len_chars();
        let preferred = self.preferred_col.take().unwrap_or(col);
        let head = match cmd {
            MoveLeft | SelectLeft => self.adjacent(sel.head, true),
            MoveRight | SelectRight => self.adjacent(sel.head, false),
            MoveWordLeft | MoveWordRight => self.word(sel.head, cmd == MoveWordLeft),
            MoveDocStart => 0,
            MoveDocEnd | SelectAll => len,
            MoveLineStart | SelectLineStart => self.doc.line_to_char(line),
            MoveLineEnd | SelectLineEnd => self.doc.line_col_to_char(line, usize::MAX),
            MoveUp | MoveDown | SelectUp | SelectDown | PageUp | PageDown => {
                self.preferred_col = Some(preferred);
                let step = if matches!(cmd, PageUp | PageDown) {
                    self.page_step()
                } else {
                    1
                };
                let target = if matches!(cmd, MoveUp | SelectUp | PageUp) {
                    line.saturating_sub(step)
                } else {
                    (line + step).min(self.doc.len_lines() - 1)
                };
                if self.page.enabled && self.page.width > 0 {
                    self.vertical_move(
                        line,
                        col,
                        step,
                        matches!(cmd, MoveUp | SelectUp | PageUp),
                        matches!(cmd, PageUp | PageDown),
                    )
                } else {
                    self.doc.line_col_to_char(target, preferred)
                }
            }
            _ => unreachable!(),
        };
        let anchor = match cmd {
            SelectAll => 0,
            SelectLeft | SelectRight | SelectUp | SelectDown | SelectLineStart | SelectLineEnd => {
                sel.anchor
            }
            _ => head,
        };
        self.select(Selection { anchor, head });
        let row = self
            .projection
            .doc_line_to_vrow(self.doc.len_lines(), self.doc.char_to_line(head));
        if !self.page.enabled {
            self.scroll_top = self.follow_row(row);
        }
    }
    fn word(&self, mut pos: usize, left: bool) -> usize {
        let rope = self.doc.rope();
        let is_word = |c: char| c.is_alphanumeric() || c == '_';
        for want_word in [!left, left] {
            while if left {
                pos > 0
            } else {
                pos < rope.len_chars()
            } {
                if is_word(rope.char(pos - usize::from(left))) != want_word {
                    break;
                }
                if left {
                    pos -= 1;
                } else {
                    pos += 1;
                }
            }
        }
        pos
    }
}

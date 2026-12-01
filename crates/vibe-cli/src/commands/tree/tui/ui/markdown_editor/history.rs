use super::{EditorSnapshot, MarkdownEditor};

const HISTORY_LIMIT: usize = 64;

fn push_bounded(stack: &mut Vec<EditorSnapshot>, snapshot: EditorSnapshot) {
    if stack.len() >= HISTORY_LIMIT {
        stack.remove(0);
    }
    stack.push(snapshot);
}

impl MarkdownEditor {
    /// Capture document and caret state without changing the undo stack.
    pub fn snapshot(&self) -> EditorSnapshot {
        EditorSnapshot {
            lines: self.lines.clone(),
            cursor_row: self.cursor_row,
            cursor_col: self.cursor_col,
            scroll_row: self.scroll_row,
        }
    }

    pub(super) fn remember(&mut self, before: EditorSnapshot) {
        push_bounded(&mut self.undo, before);
        self.redo.clear();
    }

    fn restore(&mut self, snapshot: EditorSnapshot) {
        self.lines = snapshot.lines;
        self.cursor_row = snapshot.cursor_row;
        self.cursor_col = snapshot.cursor_col;
        self.scroll_row = snapshot.scroll_row;
        self.ensure_visible();
        self.text_changed();
    }

    /// Undo one atomic editing event. Navigation never adds undo entries.
    pub fn undo(&mut self) {
        if let Some(previous) = self.undo.pop() {
            let current = self.snapshot();
            push_bounded(&mut self.redo, current);
            self.restore(previous);
        }
    }

    /// Replay one undone edit, restoring its caret and scrolling as well.
    pub fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            let current = self.snapshot();
            push_bounded(&mut self.undo, current);
            self.restore(next);
        }
    }
}

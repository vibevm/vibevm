#![deny(unsafe_code)]

specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::Theme;
use crate::commands::tree::tui::ui::editor::{
    EditorCommand, EditorPosition, KeyStroke, Keymap, SelectionSet, TextDocument, TextEditorWidget,
};
use ratatui_core::{buffer::Buffer, layout::Rect, text::Line};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::{cell::RefCell, sync::LazyLock};

pub(super) struct CommitMessageBuf {
    widget: RefCell<TextEditorWidget>,
}

impl Default for CommitMessageBuf {
    fn default() -> Self {
        Self::new("")
    }
}

impl CommitMessageBuf {
    fn new(text: &str) -> Self {
        let mut widget = TextEditorWidget::new(TextDocument::with_undo_limit(text, None, 100));
        widget.set_chrome(false, false, false);
        widget.set_surface_fill(false);
        widget.set_paint_caret(false);
        Self {
            widget: RefCell::new(widget),
        }
    }

    pub fn text(&self) -> String {
        self.widget.borrow().document().rope().to_string()
    }

    pub fn subject_len(&self) -> usize {
        Line::raw(self.widget.borrow().document().line_text(0)).width()
    }

    pub(super) fn line_count(&self) -> usize {
        self.widget.borrow().document().len_lines().max(1)
    }

    pub(super) fn lines_vec(&self) -> Vec<String> {
        let w = self.widget.borrow();
        let doc = w.document();
        (0..doc.len_lines().max(1))
            .map(|i| doc.line_text(i))
            .collect()
    }

    pub(super) fn set_lines(&mut self, lines: Vec<String>) {
        *self = Self::new(&lines.join("\n"));
    }

    pub(super) fn cursor_row_col(&self) -> (usize, usize) {
        let pos = self.widget.borrow().position(0);
        (pos.line, pos.col)
    }

    pub fn undo(&mut self) {
        self.widget.get_mut().execute(EditorCommand::Undo);
    }

    pub(super) fn insert(&mut self, text: &str) {
        let clean: String = text
            .chars()
            .filter(|c| *c == '\n' || !c.is_control())
            .collect();
        if clean.is_empty() {
            return;
        }
        // A terminal paste or an amend prefill is one edit, independent of the clipboard.
        let w = self.widget.get_mut();
        let before = w.selections().clone();
        let start = before.primary().start();
        let end = before.primary().end();
        let new_head = start + clean.chars().count();
        let after = SelectionSet::point(new_head);
        w.document_mut()
            .replace_range(start..end, &clean, before, after, "insert");
        let (line, col) = w.document().line_col(new_head);
        w.restore_position(EditorPosition {
            line,
            col,
            scroll_top: w.scroll_top(),
            view_mode: 0,
        });
    }

    pub(super) fn key(&mut self, key: KeyEvent) {
        use EditorCommand::*;
        static KEYS: LazyLock<Keymap> = LazyLock::new(Keymap::default_editor);
        let mut stroke = KeyStroke {
            code: key.code,
            modifiers: key.modifiers,
        };
        if stroke.modifiers == KeyModifiers::CONTROL | KeyModifiers::SHIFT
            && let KeyCode::Char(c @ ('Z' | 'K')) = stroke.code
        {
            stroke.code = KeyCode::Char(c.to_ascii_lowercase());
        }
        match KEYS.resolve(stroke) {
            None | Some(Save | Close | Find | Replace | GotoLine | ToggleMinimap) => {}
            Some(Undo) => self.undo(),
            Some(cmd) => {
                self.widget.get_mut().execute(cmd);
            }
        }
    }

    pub(super) fn draw(&self, area: Rect, buf: &mut Buffer, theme: &Theme, focused: bool) {
        if area.is_empty() {
            return;
        }
        let mut w = self.widget.borrow_mut();
        let pos = w.position(0);
        let top = pos.scroll_top;
        let h = usize::from(area.height);
        if pos.line < top {
            w.set_scroll_top(pos.line);
        } else if pos.line >= top + h {
            w.set_scroll_top(pos.line + 1 - h);
        }
        w.set_paint_caret(focused);
        w.draw(area, theme, buf);
    }
}

#[cfg(test)]
#[path = "message_buf_tests.rs"]
mod message_buf_tests;

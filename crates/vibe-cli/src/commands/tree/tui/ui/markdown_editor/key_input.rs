#![deny(unsafe_code)]
use super::*;
impl MarkdownEditor {
    pub fn handle_key(&mut self, key: KeyEvent) -> EditorOutcome {
        if key.kind == KeyEventKind::Release {
            return EditorOutcome::Keep;
        }
        self.mouse_scrolled = false;
        self.page.resume();
        self.mouse_cells.clear();
        self.mouse_keys.clear();
        self.clamp_cursor();
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        if alt && !ctrl && !key.modifiers.contains(KeyModifiers::SHIFT) {
            match key.code {
                KeyCode::Left => return EditorOutcome::NavigateBack,
                KeyCode::Right => return EditorOutcome::NavigateForward,
                KeyCode::Char('e' | 'E') => return EditorOutcome::NavigateLastEdit,
                _ => {}
            }
        }
        if let Some(outcome) = self.overlay_key(key) {
            return outcome;
        }
        if !self.search.open && self.preview_key(key) {
            return EditorOutcome::Keep;
        }
        if self.search_key(key)
            || self.word_key(key)
            || self.table_scroll_key(key)
            || self.page_key(key)
            || self.width_key(key)
        {
            return EditorOutcome::Keep;
        }
        if matches!(key.code, KeyCode::Esc | KeyCode::F(10))
            || (ctrl && key.code == KeyCode::Char('w'))
        {
            return if self.is_dirty() {
                EditorOutcome::PromptDiscard
            } else {
                EditorOutcome::Cancel
            };
        }
        let command = match key.code {
            KeyCode::Char(c) if ctrl => Some(c.to_ascii_lowercase()),
            _ => None,
        };
        if key.code == KeyCode::F(2) || command == Some('s') {
            return EditorOutcome::Accept(self.value());
        }
        if key.code == KeyCode::F(4) || (alt && key.code == KeyCode::Char('p')) {
            self.set_mode(if self.mode == PreviewMode::Split {
                PreviewMode::Live
            } else {
                PreviewMode::Split
            });
            return EditorOutcome::Keep;
        }
        if key.code == KeyCode::F(3) || command == Some('e') {
            self.set_mode(match self.mode {
                PreviewMode::Live | PreviewMode::Split => PreviewMode::Source,
                PreviewMode::Source => PreviewMode::Reading,
                PreviewMode::Reading => PreviewMode::Live,
            });
            return EditorOutcome::Keep;
        }
        if alt && key.code == KeyCode::Char('t') {
            self.telegram_mode = !self.telegram_mode;
            self.refresh_revision();
            return EditorOutcome::Keep;
        }
        if self.mode == PreviewMode::Reading {
            self.navigate_preview(key.code);
            return EditorOutcome::Keep;
        }
        if command == Some('d') {
            self.duplicate_line();
            return EditorOutcome::Keep;
        }
        if self.clipboard_key(command) {
            return EditorOutcome::Keep;
        }
        if command == Some('y')
            || (command == Some('z') && key.modifiers.contains(KeyModifiers::SHIFT))
        {
            self.redo();
            return EditorOutcome::Keep;
        }
        if command == Some('z') {
            self.undo();
            return EditorOutcome::Keep;
        }
        // Navigation must not clone a potentially large document or its history.
        if !alt
            && (!ctrl || matches!(key.code, KeyCode::Home | KeyCode::End))
            && matches!(
                key.code,
                KeyCode::Left
                    | KeyCode::Right
                    | KeyCode::Up
                    | KeyCode::Down
                    | KeyCode::Home
                    | KeyCode::End
                    | KeyCode::PageUp
                    | KeyCode::PageDown
            )
        {
            self.anchor(key.modifiers.contains(KeyModifiers::SHIFT));
            if !matches!(
                key.code,
                KeyCode::Up | KeyCode::Down | KeyCode::PageUp | KeyCode::PageDown
            ) {
                self.desired_visual_x = None;
            }
            if ctrl {
                self.cursor_row = usize::from(key.code == KeyCode::End) * (self.line_count() - 1);
            }
            self.navigate(key.code);
            self.ensure_visible();
            return EditorOutcome::Keep;
        }
        if ctrl && matches!(key.code, KeyCode::Left | KeyCode::Right) {
            self.begin_move(key.modifiers.contains(KeyModifiers::SHIFT));
            self.word_jump(key.code == KeyCode::Right);
            self.ensure_visible();
            return EditorOutcome::Keep;
        }
        let command = if alt {
            match key.code {
                KeyCode::Char('s') => Some('d'),
                KeyCode::Char('o') => Some('o'),
                KeyCode::Char('c') => Some('c'),
                KeyCode::Char('q') => Some('q'),
                KeyCode::Char('g') => Some('g'),
                _ => None,
            }
        } else {
            command
        };
        let formatting = matches!(
            command,
            Some('b' | 'i' | 'u' | 'd' | 'o' | 'c' | 'h' | 'q' | 'k')
        );
        let image = command == Some('g') && !self.telegram_mode;
        let plain_edit = command.is_none()
            && match key.code {
                KeyCode::Char(_) => !key.modifiers.contains(KeyModifiers::ALT),
                KeyCode::Enter | KeyCode::Backspace | KeyCode::Delete | KeyCode::Tab => true,
                _ => false,
            };
        if !formatting && !image && !plain_edit {
            return EditorOutcome::Keep;
        }
        if plain_edit && self.selection().is_some() {
            match key.code {
                KeyCode::Enter => self.newline(),
                KeyCode::Char(c) => self.splice_text(&c.to_string()),
                KeyCode::Tab => self.splice_text("  "),
                _ => self.splice_text(""),
            }
            return EditorOutcome::Keep;
        }
        match (command, key.code) {
            (Some('b'), _) => self.wrap_word("**", "bold"),
            (Some('i'), _) => self.wrap_word("*", "italic"),
            (Some('u'), _) => self.wrap_word("__", "underline"),
            (Some('d'), _) => self.wrap_word("~~", "strike"),
            (Some('o'), _) => self.wrap_word("||", "spoiler"),
            (Some('c'), _) => self.wrap_word("`", "code"),
            (Some('h'), _) => self.cycle_heading(),
            (Some('q'), _) => self.cycle_quote(),
            (Some('k'), _) => self.insert_link(),
            (Some('g'), _) => {
                let start = self.cursor_col;
                self.insert("![alt](./image.png)");
                self.cursor_col = start + 2;
            }
            (None, KeyCode::Char(c)) => self.insert(&c.to_string()),
            (None, KeyCode::Enter) => self.newline(),
            (None, KeyCode::Backspace) => self.backspace(),
            (None, KeyCode::Delete) => self.delete(),
            (None, KeyCode::Tab) => self.insert("  "),
            _ => {}
        }
        self.ensure_visible();
        EditorOutcome::Keep
    }
}

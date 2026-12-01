//! Reusable Unicode-safe Markdown editing controller; rendering lives in `view`.
use crate::commands::tg_i18n::UiLang;
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

#[path = "markdown_editor/editing.rs"]
mod editing;
#[path = "markdown_editor/history.rs"]
mod history;
#[cfg(test)]
#[path = "markdown_editor/tests.rs"]
mod tests;
#[path = "markdown_editor/view.rs"]
mod view;

/// The rendered presentation. Split mode keeps the editable pane active.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PreviewMode {
    #[default]
    Edit,
    Split,
    Preview,
}

/// Result of a keyboard event; the caller owns discard confirmation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditorOutcome {
    Keep,
    Accept(String),
    Cancel,
    PromptDiscard,
}

/// Semantic character-limit state; the limit is advisory, never truncates text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CharacterLimitStatus {
    Normal,
    Warning,
    Exceeded,
}

/// One atomic editing state, including cursor and source scroll position.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorSnapshot {
    pub lines: Vec<String>,
    pub cursor_row: usize,
    pub cursor_col: usize,
    pub scroll_row: usize,
}

/// A multi-line Markdown buffer with bounded undo/redo history.
#[derive(Clone, Debug)]
pub struct MarkdownEditor {
    lines: Vec<String>,
    cursor_row: usize,
    cursor_col: usize,
    scroll_row: usize,
    title: String,
    lang: UiLang,
    char_limit: Option<usize>,
    mode: PreviewMode,
    preview_scroll: usize,
    viewport_width: u16,
    viewport_height: u16,
    original: String,
    undo: Vec<EditorSnapshot>,
    redo: Vec<EditorSnapshot>,
}

impl MarkdownEditor {
    pub(crate) fn new(
        initial_text: impl Into<String>,
        title: impl Into<String>,
        lang: UiLang,
    ) -> Self {
        let original = initial_text.into();
        Self {
            lines: original.split('\n').map(str::to_owned).collect(),
            cursor_row: 0,
            cursor_col: 0,
            scroll_row: 0,
            title: title.into(),
            lang,
            char_limit: None,
            mode: PreviewMode::Edit,
            preview_scroll: 0,
            viewport_width: 0,
            viewport_height: 1,
            original,
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    #[must_use]
    pub fn with_char_limit(mut self, limit: Option<usize>) -> Self {
        self.char_limit = limit;
        self
    }

    pub fn value(&self) -> String {
        self.lines.join("\n")
    }

    pub fn is_dirty(&self) -> bool {
        self.value() != self.original
    }

    pub fn char_count(&self) -> usize {
        self.lines
            .iter()
            .map(|line| line.chars().count())
            .sum::<usize>()
            + self.lines.len().saturating_sub(1)
    }

    pub fn word_count(&self) -> usize {
        self.lines
            .iter()
            .map(|line| line.split_whitespace().count())
            .sum()
    }

    pub fn limit_status(&self) -> CharacterLimitStatus {
        let Some(limit) = self.char_limit else {
            return CharacterLimitStatus::Normal;
        };
        let count = self.char_count();
        if count > limit {
            CharacterLimitStatus::Exceeded
        } else if (count as u128) * 100 >= (limit as u128) * 85 {
            CharacterLimitStatus::Warning
        } else {
            CharacterLimitStatus::Normal
        }
    }

    pub fn preview_mode(&self) -> PreviewMode {
        self.mode
    }

    pub fn mode(&self) -> PreviewMode {
        self.mode
    }

    /// Renderer supplies total available width and editable content rows.
    pub fn set_viewport(&mut self, width: u16, height: u16) {
        self.viewport_width = width;
        self.viewport_height = height.max(1);
        if width < 120 && self.mode == PreviewMode::Split {
            self.mode = PreviewMode::Preview;
        }
        self.ensure_visible();
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> EditorOutcome {
        if key.kind == KeyEventKind::Release {
            return EditorOutcome::Keep;
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if key.code == KeyCode::Esc {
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
        if command == Some('s') {
            return EditorOutcome::Accept(self.value());
        }
        if key.code == KeyCode::F(3) || command == Some('p') {
            self.mode = match self.mode {
                PreviewMode::Edit if self.viewport_width >= 120 => PreviewMode::Split,
                PreviewMode::Edit | PreviewMode::Split => PreviewMode::Preview,
                PreviewMode::Preview => PreviewMode::Edit,
            };
            return EditorOutcome::Keep;
        }
        if self.mode == PreviewMode::Preview {
            self.navigate_preview(key.code);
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
        let before = self.snapshot();
        match (command, key.code) {
            (Some('b'), _) => self.wrap_word("**", "bold"),
            (Some('i'), _) => self.wrap_word("*", "italic"),
            (Some('k'), _) => self.wrap_word("`", "code"),
            (Some('h'), _) => self.cycle_heading(),
            (Some('l'), _) => {
                self.insert("[text](url)");
                self.cursor_col = self.cursor_col.saturating_sub(10);
            }
            (_, KeyCode::Left) if ctrl => self.word_jump(false),
            (_, KeyCode::Right) if ctrl => self.word_jump(true),
            (None, KeyCode::Char(c)) if !key.modifiers.contains(KeyModifiers::ALT) => {
                self.insert(&c.to_string());
            }
            (None, KeyCode::Enter) => self.newline(),
            (None, KeyCode::Backspace) => self.backspace(),
            (None, KeyCode::Delete) => self.delete(),
            (None, KeyCode::Tab) => self.insert("  "),
            (None, code) => self.navigate(code),
            _ => {}
        }
        self.ensure_visible();
        if before.lines != self.lines {
            self.remember(before);
        }
        EditorOutcome::Keep
    }

    fn navigate_preview(&mut self, code: KeyCode) {
        let page = usize::from(self.viewport_height);
        self.preview_scroll = match code {
            KeyCode::Up => self.preview_scroll.saturating_sub(1),
            KeyCode::Down => self.preview_scroll.saturating_add(1),
            KeyCode::PageUp => self.preview_scroll.saturating_sub(page),
            KeyCode::PageDown => self.preview_scroll.saturating_add(page),
            KeyCode::Home => 0,
            // Rendering can wrap source lines, so its final clamp owns the bound.
            KeyCode::End => usize::MAX,
            _ => self.preview_scroll,
        };
    }

    fn ensure_visible(&mut self) {
        let height = usize::from(self.viewport_height);
        if self.cursor_row < self.scroll_row {
            self.scroll_row = self.cursor_row;
        } else if self.cursor_row >= self.scroll_row.saturating_add(height) {
            self.scroll_row = self.cursor_row.saturating_sub(height - 1);
        }
    }
}

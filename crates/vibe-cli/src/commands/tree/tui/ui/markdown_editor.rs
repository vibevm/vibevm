//! Reusable Unicode-safe Markdown editing controller; rendering lives in `view`.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-037#components");
use crate::commands::tg_i18n::UiLang;
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use std::path::PathBuf;
use vibe_registry::spot::markdown::{TelegramReport, telegram_diagnostics};

#[path = "markdown_editor/body.rs"]
mod body;
#[path = "markdown_editor/config.rs"]
mod config;
#[path = "markdown_editor/decorations.rs"]
mod decorations;
#[path = "markdown_editor/fence_index.rs"]
mod fence_index;
#[path = "markdown_editor/images.rs"]
mod images;
pub use config::MarkdownEditorConfig;

#[path = "markdown_editor/editing.rs"]
mod editing;
#[path = "markdown_editor/search.rs"]
mod search;
#[path = "markdown_editor/selection.rs"]
mod selection;
type Pos = (usize, usize);
#[path = "markdown_editor/history.rs"]
mod history;
#[path = "markdown_editor/mouse.rs"]
mod mouse;
#[cfg(test)]
#[path = "markdown_editor/polish_tests.rs"]
mod polish_tests;
#[cfg(test)]
#[path = "markdown_editor/tests.rs"]
mod tests;
#[path = "markdown_editor/view.rs"]
mod view;
#[path = "markdown_editor/width.rs"]
mod width;
pub use width::EditorWidthMode;

/// Live, Split and Source are editable; Reading is a distraction-free preview.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PreviewMode {
    #[default]
    Live,
    Split,
    Source,
    Reading,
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
    dirty: bool,
    telegram_mode: bool,
    base_dir: Option<PathBuf>,
    diagnostics: Option<TelegramReport>,
    images: images::ImageCache,
    revision: u64,
    refreshed_revision: Option<u64>,
    undo: Vec<EditorSnapshot>,
    redo: Vec<EditorSnapshot>,
    pub width_mode: EditorWidthMode,
    pub column_width: u16,
    mouse_cells: Vec<(ratatui_core::layout::Rect, usize, usize)>,
    mouse_keys: Vec<(ratatui_core::layout::Rect, KeyEvent)>,
    mouse_scrolled: bool,
    desired_visual_x: Option<usize>,
    selection_anchor: Option<Pos>,
    clipboard: String,
    osc52_outbox: Option<String>,
    search: search::SearchBar,
}

impl MarkdownEditor {
    pub fn new(initial_text: impl Into<String>, title: impl Into<String>, lang: UiLang) -> Self {
        Self::with_config(initial_text, MarkdownEditorConfig::document(title, lang))
    }

    pub fn with_config(initial_text: impl Into<String>, config: MarkdownEditorConfig) -> Self {
        let original = initial_text.into();
        let (width_mode, column_width) = width::saved_defaults();
        let mut editor = Self {
            lines: original.split('\n').map(str::to_owned).collect(),
            cursor_row: 0,
            cursor_col: 0,
            scroll_row: 0,
            title: config.title,
            lang: config.lang,
            char_limit: config.char_limit,
            mode: PreviewMode::Live,
            preview_scroll: 0,
            viewport_width: 0,
            viewport_height: 1,
            original,
            dirty: false,
            telegram_mode: config.telegram_mode,
            base_dir: config.base_dir,
            diagnostics: None,
            images: images::ImageCache::default(),
            revision: 0,
            refreshed_revision: None,
            undo: Vec::new(),
            redo: Vec::new(),
            width_mode,
            column_width,
            mouse_cells: Vec::new(),
            mouse_keys: Vec::new(),
            mouse_scrolled: false,
            desired_visual_x: None,
            selection_anchor: None,
            clipboard: String::new(),
            osc52_outbox: None,
            search: Default::default(),
        };
        editor.refresh_revision();
        editor
    }

    /// Refresh derived state only after a document revision, never while drawing.
    fn refresh_revision(&mut self) {
        if self.refreshed_revision == Some(self.revision) {
            return;
        }
        self.dirty = !self
            .lines
            .iter()
            .map(String::as_str)
            .eq(self.original.split('\n'));
        // Retain a report even outside Telegram mode so toggling is allocation-free.
        self.diagnostics = Some(telegram_diagnostics(&self.value()));
        self.images.refresh(self.base_dir.as_deref(), &self.lines);
        self.refreshed_revision = Some(self.revision);
    }

    fn text_changed(&mut self) {
        self.begin_move(false);
        self.mouse_cells.clear();
        self.revision = self.revision.wrapping_add(1);
        self.refresh_revision();
    }

    pub fn telegram_mode(&self) -> bool {
        self.telegram_mode
    }

    pub fn diagnostics(&self) -> Option<&TelegramReport> {
        self.diagnostics.as_ref()
    }

    #[must_use]
    pub fn with_char_limit(mut self, limit: Option<usize>) -> Self {
        self.char_limit = limit;
        self
    }

    pub fn value(&self) -> String {
        self.lines.join("\n")
    }

    pub fn mark_saved(&mut self) {
        self.original = self.value();
        self.dirty = false;
    }

    pub fn set_cursor_line(&mut self, one_based_line: usize) {
        self.begin_move(false);
        self.cursor_row = one_based_line.clamp(1, self.lines.len()) - 1;
        self.cursor_col = 0;
        self.mouse_scrolled = false;
        self.mouse_cells.clear();
        self.scroll_row = self.cursor_row;
        self.preview_scroll = self.cursor_row;
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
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
        let (count, limit) = if self.telegram_mode {
            let Some(report) = self.diagnostics.as_ref() else {
                return CharacterLimitStatus::Normal;
            };
            (report.rendered_utf16, report.limit_utf16)
        } else if let Some(limit) = self.char_limit {
            (self.char_count(), limit)
        } else {
            return CharacterLimitStatus::Normal;
        };
        if count > limit {
            CharacterLimitStatus::Exceeded
        } else if if self.telegram_mode {
            count >= 870
        } else {
            (count as u128) * 100 >= (limit as u128) * 85
        } {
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
        // Live preview uses visual rows; body rendering owns its scroll offset.
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> EditorOutcome {
        if key.kind == KeyEventKind::Release {
            return EditorOutcome::Keep;
        }
        self.mouse_scrolled = false;
        self.mouse_cells.clear();
        self.mouse_keys.clear();
        self.clamp_cursor();
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        if self.search_key(key) || self.width_key(key) {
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
            self.mode = if self.mode == PreviewMode::Split {
                PreviewMode::Live
            } else {
                PreviewMode::Split
            };
            return EditorOutcome::Keep;
        }
        if key.code == KeyCode::F(3) || command == Some('e') {
            self.mode = match self.mode {
                PreviewMode::Live | PreviewMode::Split => PreviewMode::Source,
                PreviewMode::Source => PreviewMode::Reading,
                PreviewMode::Reading => PreviewMode::Live,
            };
            return EditorOutcome::Keep;
        }
        if alt && key.code == KeyCode::Char('t') {
            self.telegram_mode = !self.telegram_mode;
            return EditorOutcome::Keep;
        }
        if self.mode == PreviewMode::Reading {
            self.navigate_preview(key.code);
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
        if (!ctrl || matches!(key.code, KeyCode::Home | KeyCode::End))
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
            if !matches!(key.code, KeyCode::Up | KeyCode::Down) {
                self.desired_visual_x = None;
            }
            if ctrl {
                self.cursor_row = usize::from(key.code == KeyCode::End) * (self.lines.len() - 1);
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
                KeyCode::Char('1' | '2' | '3') => Some('h'),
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
        let before = self.snapshot();
        let removed = plain_edit && self.remove_selection();
        match (command, key.code) {
            (None, KeyCode::Backspace | KeyCode::Delete) if removed => (),
            (Some('b'), _) => self.wrap_word("**", "bold"),
            (Some('i'), _) => self.wrap_word("*", "italic"),
            (Some('u'), _) => self.wrap_word("__", "underline"),
            (Some('d'), _) => self.wrap_word("~~", "strike"),
            (Some('o'), _) => self.wrap_word("||", "spoiler"),
            (Some('c'), _) => self.wrap_word("`", "code"),
            (Some('h'), KeyCode::Char(c)) if alt => {
                let line = self.lines[self.cursor_row]
                    .trim_start_matches('#')
                    .trim_start();
                let prefix = format!("{} ", "#".repeat(c.to_digit(10).unwrap_or(1) as usize));
                self.lines[self.cursor_row] = format!("{prefix}{line}");
                self.cursor_col = prefix.chars().count();
            }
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
        if before.lines != self.lines {
            self.remember(before);
            self.text_changed();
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
        if self.mode != PreviewMode::Source {
            return;
        }
        let height = usize::from(self.viewport_height);
        if self.cursor_row < self.scroll_row {
            self.scroll_row = self.cursor_row;
        } else if self.cursor_row >= self.scroll_row.saturating_add(height) {
            self.scroll_row = self.cursor_row.saturating_sub(height - 1);
        }
    }
}

#[cfg(test)]
#[path = "markdown_editor/overhaul_visual_tests.rs"]
mod overhaul_visual_tests;

#[cfg(test)]
#[path = "markdown_editor/overhaul_editing_tests.rs"]
mod overhaul_editing_tests;

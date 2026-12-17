//! Reusable Unicode-safe Markdown editing controller; rendering lives in `view`.
#![deny(unsafe_code)]
use super::editor::{EditorPosition, TextDocument};
use fence_index::FenceStateIndex;
use search::metrics::DocumentMetrics;
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-037#components");
use crate::commands::tg_i18n::UiLang;
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use std::path::PathBuf;
use vibe_registry::spot::markdown::TelegramReport;

#[path = "markdown_editor/body.rs"]
mod body;
#[path = "markdown_editor/config.rs"]
mod config;
#[path = "markdown_editor/decorations.rs"]
mod decorations;
#[path = "markdown_editor/fence_index.rs"]
mod fence_index;
mod fence_syntax;
#[path = "markdown_editor/images.rs"]
mod images;
pub use config::MarkdownEditorConfig;

#[path = "markdown_editor/editing.rs"]
mod editing;
#[path = "markdown_editor/menu.rs"]
mod menu;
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
mod visual_layout;
#[cfg(test)]
#[path = "markdown_editor/w2_md_caveats_b_tests.rs"]
mod w2_md_caveats_b_tests;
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
    NavigateBack,
    NavigateForward,
    NavigateLastEdit,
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
pub struct MarkdownEditor {
    doc: TextDocument,
    saved: ropey::Rope,
    fences: FenceStateIndex,
    fence_syntax: fence_syntax::FenceSyntax,
    metrics: DocumentMetrics,
    image_index: images::ImageIndex,
    last_layout_lines: usize,
    cursor_row: usize,
    cursor_col: usize,
    scroll_row: usize,
    title: String,
    lang: UiLang,
    char_limit: Option<usize>,
    mode: PreviewMode,
    reading_locked: bool,
    pending_nav_checkpoint: Option<EditorPosition>,
    preview_scroll: usize,
    viewport_width: visual_layout::PaneWidth,
    viewport_height: u16,
    dirty: bool,
    telegram_mode: bool,
    base_dir: Option<PathBuf>,
    diagnostics: Option<TelegramReport>,
    images: images::ImageCache,
    revision: u64,
    refreshed_revision: Option<u64>,
    undo: Vec<history::Location>,
    redo: Vec<history::Location>,
    pub width_mode: EditorWidthMode,
    pub column_width: u16,
    mouse_cells: Vec<(ratatui_core::layout::Rect, usize, usize)>,
    mouse_keys: Vec<(ratatui_core::layout::Rect, KeyEvent)>,
    mouse_scrolled: bool,
    desired_visual_x: Option<usize>,
    selection_anchor: Option<Pos>,
    clipboard: String,
    osc52_outbox: Option<String>,
    overlay: menu::Overlay,
    search: search::SearchBar,
}

impl MarkdownEditor {
    pub fn new(initial_text: impl Into<String>, title: impl Into<String>, lang: UiLang) -> Self {
        Self::with_config(initial_text, MarkdownEditorConfig::document(title, lang))
    }

    pub fn with_config(initial_text: impl Into<String>, config: MarkdownEditorConfig) -> Self {
        let doc = TextDocument::from_verbatim_str(&initial_text.into(), None, 64);
        let fences = FenceStateIndex::from_rope(doc.rope());
        let image_index = images::ImageIndex::from_rope(doc.rope(), &fences);
        let metrics = DocumentMetrics::from_document(&doc, config.telegram_mode);
        let (width_mode, column_width) = width::saved_defaults();
        let mut editor = Self {
            saved: doc.rope().clone(),
            doc,
            fences,
            fence_syntax: Default::default(),
            image_index,
            metrics,
            last_layout_lines: 0,
            cursor_row: 0,
            cursor_col: 0,
            scroll_row: 0,
            title: config.title,
            lang: config.lang,
            char_limit: config.char_limit,
            mode: PreviewMode::Live,
            reading_locked: false,
            pending_nav_checkpoint: None,
            preview_scroll: 0,
            viewport_width: Default::default(),
            viewport_height: 1,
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
            overlay: Default::default(),
            search: Default::default(),
        };
        editor
            .images
            .refresh_index(editor.base_dir.as_deref(), &editor.image_index);
        editor.sync_fence_syntax(None);
        editor.refresh_revision();
        editor
    }

    /// Refresh derived state only after a document revision, never while drawing.
    fn refresh_revision(&mut self) {
        self.diagnostics = self
            .telegram_mode
            .then(|| self.metrics.ensure_telegram_report(&self.doc).clone());
        self.refreshed_revision = Some(self.revision);
    }

    fn line_count(&self) -> usize {
        self.doc.len_lines()
    }
    fn line_text(&self, row: usize) -> String {
        self.doc.line_text(row)
    }
    #[cfg(test)]
    pub(super) fn last_layout_lines(&self) -> usize {
        self.last_layout_lines
    }
    #[cfg(test)]
    pub(super) fn metrics_telegram_parse_count(&self) -> usize {
        self.metrics.telegram_parse_count()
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
        self.doc.rope().to_string()
    }

    pub fn mark_saved(&mut self) {
        self.saved = self.doc.rope().clone();
        self.doc.mark_saved();
        self.metrics.mark_saved(&self.doc);
        self.dirty = false;
    }

    pub(crate) fn set_reading_locked(&mut self, locked: bool) {
        self.reading_locked = locked;
        if locked {
            self.set_mode(PreviewMode::Reading);
        }
    }

    fn set_mode(&mut self, mode: PreviewMode) {
        self.mode = if self.reading_locked {
            PreviewMode::Reading
        } else {
            mode
        };
        if self.mode == PreviewMode::Reading {
            self.search.replacement = None;
            self.search.editing = false;
        }
    }

    pub(crate) fn position(&self) -> EditorPosition {
        EditorPosition {
            line: self.cursor_row,
            col: self.cursor_col,
            scroll_top: self.scroll_row,
            view_mode: match self.mode {
                PreviewMode::Live => 0,
                PreviewMode::Source => 1,
                PreviewMode::Reading => 2,
                PreviewMode::Split => 3,
            },
        }
    }

    pub(crate) fn restore_position(&mut self, pos: EditorPosition) {
        self.begin_move(false);
        self.mouse_cells.clear();
        self.mouse_scrolled = false;
        self.cursor_row = pos.line;
        self.cursor_col = pos.col;
        self.clamp_cursor();
        self.scroll_row = pos.scroll_top.min(self.line_count() - 1);
        self.preview_scroll = self.scroll_row;
        self.set_mode(match pos.view_mode {
            1 => PreviewMode::Source,
            2 => PreviewMode::Reading,
            3 => PreviewMode::Split,
            _ => PreviewMode::Live,
        });
    }

    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    pub(crate) fn take_nav_checkpoint(&mut self) -> Option<EditorPosition> {
        self.pending_nav_checkpoint.take()
    }

    pub fn set_cursor_line(&mut self, one_based_line: usize) {
        self.begin_move(false);
        self.cursor_row = one_based_line.clamp(1, self.line_count()) - 1;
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
        self.metrics.char_count(&self.doc)
    }

    pub fn word_count(&self) -> usize {
        self.metrics.word_count()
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
        self.viewport_width.cells = width;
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
        if alt && !ctrl {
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
            (Some('h'), KeyCode::Char(c)) if alt => {
                let text = self.line_text(self.cursor_row);
                let body = text.trim_start_matches(' ');
                let padding = &text[..text.len() - body.len()];
                let line = body.trim_start_matches('#').trim_start();
                let prefix = format!("{} ", "#".repeat(c.to_digit(10).unwrap_or(1) as usize));
                self.replace_line(&format!("{padding}{prefix}{line}"));
                self.cursor_col = padding.len() + prefix.len();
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

#[cfg(test)]
#[path = "markdown_editor/w5_md_scaling_tests.rs"]
mod w5_md_scaling_tests;

#[cfg(test)]
#[path = "markdown_editor/w5_md_keys_tests.rs"]
mod w5_md_keys_tests;

#[cfg(test)]
#[path = "markdown_editor/w6_md_polish_tests.rs"]
mod w6_md_polish_tests;

#![deny(unsafe_code)]
//! Reusable Unicode-safe Markdown editing controller; rendering lives in `view`.
use super::editor::{EditorPosition, TextDocument};
use fence_index::FenceStateIndex;
use search::metrics::DocumentMetrics;
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-037#components");
use crate::commands::tg_i18n::UiLang;
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use std::path::PathBuf;
use vibe_registry::spot::markdown::TelegramReport;

mod active;
mod body;
mod body_page;
mod config;
mod decorations;
mod fence_index;
mod fence_syntax;
mod front_matter;
mod images;
mod injections;
mod page;
mod page_lines;
#[cfg(test)]
mod page_tests;
pub(crate) mod review_overlay;
pub use config::MarkdownEditorConfig;

mod context_ops;
mod editing;
mod list_ops;
mod table_ops;
mod word_ops;
pub(crate) use context_ops::MarkdownRequest;
mod menu;
mod search;
mod section_ops;
mod selection;
#[cfg(test)]
mod word_ops_tests;
type Pos = (usize, usize);
mod history;
mod limit;
mod mouse;
#[cfg(test)]
mod polish_tests;
#[cfg(test)]
mod tests;
mod view;
mod visual_layout;
#[cfg(test)]
mod w2_md_caveats_b_tests;
mod width;
pub use width::EditorWidthMode;

#[derive(Default, Debug, PartialEq, Eq)]
pub(crate) struct MarkdownActiveFlags {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub spoiler: bool,
    pub code: bool,
    pub bullet_list: bool,
    pub numbered_list: bool,
    pub task_list: bool,
    pub quote: bool,
    pub heading_level: u8,
}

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
    transient_row: Option<usize>,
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
    properties: std::cell::OnceCell<Option<front_matter::Properties>>,
    injection_cache: std::cell::OnceCell<injections::Cache>,
    table_scroll: body_page::TableScroll,
    cached_outline: std::cell::OnceCell<section_ops::Outline>,
    cached_manual_wrap_col: std::cell::OnceCell<Option<u16>>,
    refreshed_revision: Option<u64>,
    pub(crate) trailing: &'static str,
    undo: Vec<history::Location>,
    redo: Vec<history::Location>,
    pub width_mode: EditorWidthMode,
    pub column_width: u16,
    mouse_cells: Vec<(ratatui_core::layout::Rect, usize, usize)>,
    mouse_keys: Vec<(ratatui_core::layout::Rect, KeyEvent)>,
    mouse_scrolled: bool,
    page: page::Page,
    desired_visual_x: Option<usize>,
    selection_anchor: Option<Pos>,
    clicks: mouse::Clicks,
    host_request: Option<MarkdownRequest>,
    clipboard: String,
    osc52_outbox: Option<String>,
    pub(crate) file_session: bool,
    pub(crate) zen_requested: bool,
    pub(crate) zen: bool,
    pub(crate) zen_dim: bool,
    overlay: menu::Overlay,
    search: search::SearchBar,
}

impl MarkdownEditor {
    pub fn new(initial_text: impl Into<String>, title: impl Into<String>, lang: UiLang) -> Self {
        Self::with_config(initial_text, MarkdownEditorConfig::document(title, lang))
    }

    pub(crate) fn document(&self) -> &TextDocument {
        &self.doc
    }

    pub fn with_config(initial_text: impl Into<String>, config: MarkdownEditorConfig) -> Self {
        let mut doc = TextDocument::from_verbatim_str(&initial_text.into(), None, 64);
        doc.set_splice_journal(true);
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
            transient_row: None,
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
            cached_outline: Default::default(),
            properties: Default::default(),
            injection_cache: Default::default(),
            table_scroll: Default::default(),
            cached_manual_wrap_col: Default::default(),
            refreshed_revision: None,
            trailing: "",
            undo: Vec::new(),
            redo: Vec::new(),
            width_mode,
            column_width,
            mouse_cells: Vec::new(),
            mouse_keys: Vec::new(),
            mouse_scrolled: false,
            page: Default::default(),
            desired_visual_x: None,
            selection_anchor: None,
            clicks: Default::default(),
            host_request: None,
            clipboard: String::new(),
            osc52_outbox: None,
            file_session: false,
            zen_requested: false,
            zen: false,
            zen_dim: false,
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

    pub(crate) fn line_count(&self) -> usize {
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
        self.transient_row = None;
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

    pub(crate) fn set_mode(&mut self, mode: PreviewMode) {
        if self.zen && mode == PreviewMode::Split {
            return;
        }
        if mode != PreviewMode::Reading || self.mode != mode {
            self.table_scroll = Default::default();
        }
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
            col: self.table_scroll.first_column().unwrap_or(self.cursor_col),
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
        self.page.resume();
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
        self.leave_transient();
        self.cursor_col = 0;
        self.mouse_scrolled = false;
        self.page.resume();
        self.mouse_cells.clear();
        self.scroll_row = self.cursor_row;
        self.preview_scroll = self.cursor_row;
    }

    pub(crate) fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn char_count(&self) -> usize {
        self.metrics.char_count(&self.doc)
    }

    pub fn word_count(&self) -> usize {
        self.metrics.word_count()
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

#[cfg(test)]
mod overhaul_visual_tests;

#[cfg(test)]
mod overhaul_editing_tests;

#[cfg(test)]
mod w5_md_scaling_tests;

#[cfg(test)]
mod w5_md_keys_tests;

#[cfg(test)]
mod w6_md_polish_tests;

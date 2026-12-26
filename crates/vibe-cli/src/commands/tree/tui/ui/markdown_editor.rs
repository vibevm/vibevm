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

pub(crate) use super::markdown_highlight::render_safe;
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
mod transfer;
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
    pub(crate) preview_path: String,
    transfer: transfer::Transfer,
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
            preview_path: String::new(),
            transfer: Default::default(),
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
        editor.initialize_syntax();
        editor.refresh_revision();
        editor
    }

    /// Refresh derived state only after a document revision, never while drawing.
    // Only the syntax worker sees the normalized info strings. Token positions
    // are relative to the body, so the document and its cursor stay verbatim.
    fn initialize_syntax(&mut self) {
        let mut syntax_rope = None;
        for (row, _) in self.fences.closed() {
            let line = self.doc.line_text(row);
            let info = line
                .trim_start()
                .trim_start_matches(['`', '~'])
                .trim_start();
            let tag = info.split_whitespace().next().unwrap_or_default();
            if tag.eq_ignore_ascii_case("arkts") || tag.eq_ignore_ascii_case("ets") {
                let rope = syntax_rope.get_or_insert_with(|| self.doc.rope().clone());
                let at = rope.line_to_char(row) + line[..line.len() - info.len()].chars().count();
                rope.remove(at..at + tag.len());
                rope.insert(at, "ts");
            }
        }
        if let Some(rope) = syntax_rope {
            self.fence_syntax = fence_syntax::FenceSyntax::new(&rope, &self.fences)
        } else {
            self.sync_fence_syntax(None)
        }
    }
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
        let text = self.doc.line_text(row);
        if self.mode != PreviewMode::Reading || self.fences.fence_before(row).is_some() {
            return text;
        }
        if let Some(name) = vibe_agents::chat::markdown::callout(&text) {
            return format!("> **{name}**");
        }
        let mut safe = vibe_agents::chat::markdown::render(&text);
        // Concealing a destination must not conceal its directional override.
        let bidi = |c: char| matches!(c,'\u{061c}'|'\u{200e}'|'\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}');
        if text.matches(bidi).count() > safe.matches(bidi).count() {
            safe.push('⇄')
        }
        safe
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
}
mod key_input;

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

#[test]
fn markdown_read_only_preserves_source() {
    let raw = "[Label](/private/a)\n> [!NOTE]\n```arkts\nconst x = 1\n```";
    let mut e = MarkdownEditor::new(raw, "doc", UiLang::En);
    e.set_reading_locked(true);
    assert_eq!(e.line_text(0), "Label");
    assert_eq!(e.line_text(1), "> **NOTE**");
    assert!(e.fence_syntax.runs_for_line(3).is_some());
    assert_eq!(e.value(), raw);
}

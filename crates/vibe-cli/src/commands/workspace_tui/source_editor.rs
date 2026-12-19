#![deny(unsafe_code)]
use super::{Buffer, EditorPrefs, Rect, Theme, UiLang};
use crate::commands::tree::tui::{
    settings::ui_prefs::{MinimapStylePref, MinimapWidthPref},
    ui::editor::*,
};
use SourceEditorOutcome::*;
use minimap::MinimapTokenColors;
use ratatui_crossterm::crossterm::event::{
    KeyCode as K, KeyEvent, KeyEventKind, KeyModifiers as M, MouseButton, MouseEvent,
    MouseEventKind,
};
use std::sync::Arc;
use std::{io::Read, ops::Range, path::Path};
use syntax::{LanguageRegistry, SyntaxSession};

#[path = "source_editor_chrome.rs"]
mod chrome;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum SourceEditorOutcome {
    Keep,
    Save,
    PromptDiscard,
    Cancel,
    NavigateBack,
    NavigateForward,
    NavigateLastEdit,
}
pub(super) enum SourceOverlay {
    LanguagePicker {
        selected: usize,
    },
    Menu {
        selected: usize,
    },
    Find {
        query: String,
        replace: Option<String>,
        focus_replace: bool,
        match_index: Option<usize>,
        match_total: usize,
        origin_pos: EditorPosition,
        origin_char: usize,
        mutated: bool,
        checkpoint_recorded: bool,
    },
    Goto {
        input: String,
    },
}
pub(super) struct SourceEditor {
    pub(super) widget: TextEditorWidget,
    title: String,
    pub(super) lang: UiLang,
    prefs: EditorPrefs,
    pub(super) plain_only: bool,
    minimap_style: MinimapStyle,
    minimap_width: MinimapWidth,
    minimap_visible: bool,
    pub(super) overlay: Option<SourceOverlay>,
    osc52: Option<String>,
    pub(super) last_minimap_rect: Rect,
    capabilities: MinimapCapabilities,
    last_match: Option<usize>,
    pending_nav_checkpoint: Option<EditorPosition>,
    viewport_restored: bool,
    key_hits: Vec<(Rect, KeyEvent)>,
    pub(super) last_body_rect: Rect,
    dragging_text: bool,
    pub(super) syntax: SyntaxSession,
    pub(super) syntax_colors: Option<Arc<MinimapTokenColors>>,
    pub(super) search_ranges: Arc<Vec<Range<usize>>>,
    pub(super) active_search_range: Option<Range<usize>>,
    pub(super) search_hit_lines: Vec<usize>,
    pub(super) active_search_line: Option<usize>,
}
impl SourceEditor {
    pub(super) fn open(
        file: std::fs::File,
        size: u64,
        path: &Path,
        lang: UiLang,
        prefs: EditorPrefs,
    ) -> anyhow::Result<Self> {
        Self::open_with_bytes(file, size, path, lang, prefs).map(|(editor, _)| editor)
    }
    pub(super) fn open_with_bytes(
        mut file: std::fs::File,
        size: u64,
        path: &Path,
        lang: UiLang,
        prefs: EditorPrefs,
    ) -> anyhow::Result<(Self, Vec<u8>)> {
        let mut bytes = Vec::new();
        file.by_ref().take(8192).read_to_end(&mut bytes)?;
        let plain =
            match encoding::classify_open(usize::try_from(size).unwrap_or(usize::MAX), &bytes) {
                OpenClass::Binary => anyhow::bail!("Binary file — open with F3 Viewer"),
                OpenClass::TooLarge { bytes } => {
                    anyhow::bail!("File exceeds 100 MiB ({bytes} B) — open with F3 Viewer")
                }
                OpenClass::PlainOnly => true,
                OpenClass::Full => false,
            };
        file.take(size.saturating_sub(bytes.len() as u64) + 1)
            .read_to_end(&mut bytes)?;
        anyhow::ensure!(bytes.len() as u64 == size, "File changed while opening");
        let doc = TextDocument::from_bytes(&bytes, Some(path.to_owned()));
        let editor = Self::from_document(doc, path.display().to_string(), lang, prefs, plain);
        Ok((editor, bytes))
    }
    pub(super) fn from_document(
        doc: TextDocument,
        title: String,
        lang: UiLang,
        prefs: EditorPrefs,
        plain_only: bool,
    ) -> Self {
        let mut widget = TextEditorWidget::new(doc);
        widget.set_surface_fill(true);
        widget.set_paint_caret(true);
        widget.set_highlight_cursor_line(true);
        widget.set_chrome(true, true, false);
        if std::env::var_os("SSH_CONNECTION").is_some() {
            widget.set_clipboard_mode(ClipboardMode::Osc52);
        }
        let mut ed = Self {
            widget,
            title,
            lang,
            prefs,
            plain_only,
            minimap_style: MinimapStyle::default(),
            minimap_width: MinimapWidth::default(),
            minimap_visible: false,
            overlay: None,
            osc52: None,
            last_minimap_rect: Rect::default(),
            capabilities: Default::default(),
            last_match: None,
            pending_nav_checkpoint: None,
            viewport_restored: false,
            key_hits: Vec::new(),
            last_body_rect: Rect::default(),
            dragging_text: false,
            syntax: SyntaxSession::new(LanguageRegistry::builtin_core()),
            syntax_colors: None,
            search_ranges: Arc::default(),
            active_search_range: None,
            search_hit_lines: Vec::new(),
            active_search_line: None,
        };
        ed.init_syntax();
        ed.apply_prefs(prefs);
        ed
    }
    #[cfg(test)]
    pub(super) fn from_text(
        text: &str,
        title: &str,
        lang: UiLang,
        prefs: EditorPrefs,
        plain_only: bool,
    ) -> Self {
        Self::from_document(
            TextDocument::from_str(
                text,
                (!title.is_empty()).then(|| std::path::PathBuf::from(title)),
            ),
            title.into(),
            lang,
            prefs,
            plain_only,
        )
    }
    pub(super) fn set_lang(&mut self, lang: UiLang) {
        self.lang = lang;
    }
    pub(super) fn revision(&self) -> u64 {
        self.document().version()
    }
    pub(super) fn take_nav_checkpoint(&mut self) -> Option<EditorPosition> {
        self.pending_nav_checkpoint.take()
    }
    pub(super) fn position(&self) -> EditorPosition {
        self.widget.position(0)
    }
    pub(super) fn restore_position(&mut self, mut pos: EditorPosition) {
        pos.line = pos.line.min(self.document().len_lines() - 1);
        pos.scroll_top = pos
            .scroll_top
            .min(self.document().len_lines().saturating_sub(1));
        self.viewport_restored = true;
        self.widget.restore_position(pos);
    }
    pub(super) fn is_dirty(&self) -> bool {
        self.document().dirty()
    }
    pub(super) fn mark_saved(&mut self) {
        self.widget.document_mut().mark_saved();
    }
    pub(super) fn document(&self) -> &TextDocument {
        self.widget.document()
    }
    pub(super) fn to_bytes(&self) -> Result<Vec<u8>, EncodeError> {
        self.document().to_bytes()
    }
    pub(super) fn minimap_style(&self) -> MinimapStyle {
        self.minimap_style
    }
    pub(super) fn minimap_visible(&self) -> bool {
        self.minimap_visible
    }
    pub(super) fn take_osc52_sequence(&mut self) -> Option<String> {
        self.osc52.take()
    }
    pub(super) fn apply_prefs(&mut self, prefs: EditorPrefs) {
        self.prefs = prefs;
        self.minimap_style = match prefs.minimap_style {
            MinimapStylePref::Braille => MinimapStyle::Braille,
            MinimapStylePref::HalfBlock => MinimapStyle::HalfBlock,
            MinimapStylePref::Overview => MinimapStyle::Overview,
            MinimapStylePref::Off => MinimapStyle::Off,
        };
        self.minimap_width = match prefs.minimap_width {
            MinimapWidthPref::Normal => MinimapWidth::Normal,
            MinimapWidthPref::Narrow => MinimapWidth::Narrow,
            MinimapWidthPref::Wide => MinimapWidth::Wide,
        };
        self.minimap_visible = prefs.minimap_visible;
        self.sync_margin();
    }
    fn margin(&self) -> MinimapProvider {
        let margin = MinimapProvider::new(
            self.document().rope().clone(),
            MinimapConfig {
                style: self.minimap_style(),
                width: self.minimap_width,
                visible: self.minimap_visible && !self.plain_only,
                capabilities: self.capabilities,
            },
        );
        match &self.syntax_colors {
            Some(tokens) => margin.with_syntax_tokens(tokens.clone()),
            None => margin,
        }
    }
    fn sync_margin(&mut self) {
        self.widget.set_right_margin(Box::new(self.margin()));
    }
    fn close(&self) -> SourceEditorOutcome {
        if self.is_dirty() {
            PromptDiscard
        } else {
            Cancel
        }
    }
    pub(super) fn handle_key(&mut self, key: KeyEvent) -> SourceEditorOutcome {
        self.handle_mapped_key(key, None)
    }
    fn handle_mapped_key(
        &mut self,
        key: KeyEvent,
        map: Option<&vibe_actions::Keymap>,
    ) -> SourceEditorOutcome {
        if key.kind == KeyEventKind::Release {
            return Keep;
        }
        let binding = match map {
            Some(map) => super::actions_catalog::editor_action_for(map, key),
            None => super::actions_catalog::editor_action(key),
        };
        let name = binding.as_ref().map(|(addr, _)| addr.name());
        match name {
            Some("back") => return NavigateBack,
            Some("forward") => return NavigateForward,
            Some("last.edit.location") => return NavigateLastEdit,
            _ => {}
        }
        if let Some(overlay) = self.overlay.take() {
            return self.overlay_key(overlay, key);
        }
        match name {
            Some("menu") => {
                self.overlay = Some(SourceOverlay::Menu { selected: 0 });
                return Keep;
            }
            Some("close") => return self.close(),
            _ => {}
        }
        // Do not let the widget re-resolve a removed default. Overlay inputs
        // above and ordinary literal text still belong to the editor.
        if binding.is_none()
            && map.is_some()
            && super::actions_catalog::editor_action(key).is_some()
        {
            return Keep;
        }
        let version = self.document().version();
        let action = if let Some((_, Some(cmd))) = binding {
            self.widget.execute(cmd)
        } else {
            self.widget.handle_key(KeyStroke {
                code: key.code,
                modifiers: key.modifiers,
            })
        };
        if self.document().version() != version {
            self.reveal_cursor();
            self.syntax_edited();
            self.sync_margin();
        }
        match action {
            EditorAction::SaveRequested => return Save,
            EditorAction::CloseRequested => return self.close(),
            EditorAction::FindRequested | EditorAction::ReplaceRequested => {
                self.last_match = None;
                self.overlay = Some(SourceOverlay::Find {
                    query: String::new(),
                    replace: (action == EditorAction::ReplaceRequested).then(String::new),
                    focus_replace: false,
                    match_index: None,
                    match_total: 0,
                    origin_pos: self.position(),
                    origin_char: self.widget.selections().primary().head,
                    mutated: false,
                    checkpoint_recorded: false,
                });
            }
            EditorAction::GotoLineRequested => {
                self.overlay = Some(SourceOverlay::Goto {
                    input: String::new(),
                })
            }
            EditorAction::ToggleMinimapRequested => {
                self.prefs.minimap_visible = !self.minimap_visible;
                self.apply_prefs(self.prefs);
            }
            EditorAction::Osc52(seq) => self.osc52 = Some(seq),
            EditorAction::LastEditLocationRequested => return NavigateLastEdit,
            EditorAction::Edited(_) | EditorAction::None => {}
        }
        Keep
    }
    fn reveal_cursor(&mut self) {
        let pos = self.position();
        let height = usize::from(self.last_minimap_rect.height.max(1));
        self.widget.set_scroll_top(
            pos.scroll_top
                .clamp((pos.line + 1).saturating_sub(height), pos.line),
        );
    }
    fn jump(&mut self, at: usize) {
        let (line, col) = self.document().line_col(at);
        self.restore_position(EditorPosition {
            line,
            col,
            ..self.position()
        });
        self.reveal_cursor();
    }
    fn replace(&mut self, range: Range<usize>, text: &str) {
        if self.document().roundtrip_lossy() {
            return;
        }
        let cursor = range.start + text.chars().count();
        let before = self.widget.selections().clone();
        self.widget.document_mut().replace_range(
            range,
            text,
            before,
            SelectionSet::point(cursor),
            "replace",
        );
        self.jump(cursor);
        self.syntax_edited();
        self.sync_margin();
        self.last_match = None;
    }
    pub(super) fn handle_mouse(&mut self, m: MouseEvent, theme: &Theme) -> SourceEditorOutcome {
        if matches!(m.kind, MouseEventKind::Up(_)) {
            self.dragging_text = false;
        }
        if matches!(
            self.overlay,
            Some(SourceOverlay::Menu { .. } | SourceOverlay::LanguagePicker { .. })
        ) {
            return Keep;
        }
        if matches!(m.kind, MouseEventKind::Down(MouseButton::Left))
            && let Some((_, key)) = self
                .key_hits
                .iter()
                .find(|(r, _)| r.contains((m.column, m.row).into()))
        {
            return self.handle_key(*key);
        }
        let rows = self.document().len_lines();
        let top = self.widget.scroll_top();
        let row = match m.kind {
            MouseEventKind::Down(MouseButton::Left)
                if self.last_minimap_rect.contains((m.column, m.row).into()) =>
            {
                self.pending_nav_checkpoint = Some(self.position());
                self.margin()
                    .row_for_click(m.row, self.last_minimap_rect, rows)
            }
            MouseEventKind::Down(MouseButton::Left)
                if self.last_body_rect.contains((m.column, m.row).into()) =>
            {
                self.widget.click_at(
                    self.last_body_rect,
                    m.column,
                    m.row,
                    m.modifiers.contains(M::SHIFT),
                    theme,
                );
                self.dragging_text = true;
                return Keep;
            }
            MouseEventKind::Drag(MouseButton::Left) if self.dragging_text => {
                self.widget
                    .drag_to(self.last_body_rect, m.column, m.row, theme);
                return Keep;
            }
            MouseEventKind::ScrollUp => top.saturating_sub(3),
            MouseEventKind::ScrollDown => (top + 3).min(rows - 1),
            _ => return Keep,
        };
        self.widget.set_scroll_top(row);
        self.sync_syntax_viewport();
        Keep
    }
    pub(super) fn handle_paste(&mut self, text: &str) {
        let text = clipboard::sanitize_paste(text, text.len());
        match &mut self.overlay {
            Some(SourceOverlay::Find {
                query,
                replace,
                focus_replace,
                ..
            }) => {
                if *focus_replace {
                    if let Some(field) = replace {
                        field.push_str(&text);
                    }
                } else {
                    query.push_str(&text);
                    self.refresh_matches(true);
                }
            }
            Some(SourceOverlay::Goto { input }) => {
                input.extend(text.chars().filter(char::is_ascii_digit))
            }
            Some(SourceOverlay::Menu { .. } | SourceOverlay::LanguagePicker { .. }) => {}
            None => {
                let before = self.revision();
                for c in text.chars() {
                    self.widget.execute(EditorCommand::InsertChar(c));
                }
                self.reveal_cursor();
                if before != self.revision() {
                    self.syntax_edited();
                }
                self.sync_margin();
            }
        }
    }
    pub(super) fn render(&mut self, area: Rect, buf: &mut Buffer, theme: &Theme) {
        self.render_live(area, buf, theme, &|_, k| k.into());
    }
    pub(super) fn render_live(
        &mut self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        label: &dyn Fn(&str, &str) -> String,
    ) {
        self.key_hits.clear();
        let area = area.intersection(buf.area);
        if area.is_empty() {
            return;
        }
        let body = self.draw_chrome(area, buf, theme, label);
        self.capabilities = MinimapCapabilities {
            area_width: area.width,
            supports_braille: true,
            tier: theme.tier(),
        };
        let margin = self.margin();
        let width = margin.width(theme).min(body.width);
        let first_frame = self.last_minimap_rect.height == 0;
        self.last_minimap_rect = Rect::new(body.right() - width, body.y, width, body.height);
        self.widget.set_right_margin(Box::new(margin));
        let resized = self.last_body_rect.height != body.height;
        self.last_body_rect = body;
        if resized && !self.search_hit_lines.is_empty() {
            self.sync_search_markers();
        }
        if first_frame && !self.viewport_restored {
            self.reveal_cursor();
        }
        self.viewport_restored = false;
        self.widget.draw(body, theme, buf);
        self.sync_syntax_viewport();
        chrome::fill_gaps(area, buf, theme);
        if let Some(SourceOverlay::Menu { selected }) = self.overlay {
            self.draw_menu(area, buf, theme, selected, label);
        } else if let Some(SourceOverlay::LanguagePicker { selected }) = self.overlay {
            self.draw_language_picker(area, buf, theme, selected);
        }
    }
}
use super::{Event, file_edit_session::SessionEditor};
use crate::commands::tree::tui::ui::EditorOutcome;
impl SessionEditor {
    pub(super) fn is_dirty(&self) -> bool {
        match self {
            Self::Source(e) => e.is_dirty(),
            Self::Markdown(e) => e.is_dirty(),
        }
    }
    pub(super) fn take_osc52_sequence(&mut self) -> Option<String> {
        match self {
            Self::Source(e) => e.take_osc52_sequence(),
            Self::Markdown(e) => e.take_osc52_sequence(),
        }
    }
    pub(super) fn revision(&self) -> u64 {
        match self {
            Self::Source(e) => e.revision(),
            Self::Markdown(e) => e.revision(),
        }
    }
    pub(super) fn restore_position(&mut self, pos: EditorPosition) {
        match self {
            Self::Source(e) => e.restore_position(pos),
            Self::Markdown(e) => e.restore_position(pos),
        }
    }
    pub(super) fn take_nav_checkpoint(&mut self) -> Option<EditorPosition> {
        match self {
            Self::Source(e) => e.take_nav_checkpoint(),
            Self::Markdown(e) => e.take_nav_checkpoint(),
        }
    }
    pub(super) fn input(
        &mut self,
        event: &Event,
        theme: &Theme,
        map: &vibe_actions::Keymap,
    ) -> SourceEditorOutcome {
        match self {
            Self::Source(e) => match event {
                Event::Key(k) => e.handle_mapped_key(*k, Some(map)),
                Event::Mouse(m) => e.handle_mouse(*m, theme),
                Event::Paste(text) => {
                    e.handle_paste(text);
                    Keep
                }
                _ => Keep,
            },
            Self::Markdown(e) => {
                let outcome = match event {
                    Event::Key(k) => e.handle_key(*k),
                    Event::Mouse(m) => e.handle_mouse(*m),
                    Event::Paste(text) => {
                        e.handle_paste(text);
                        return Keep;
                    }
                    _ => return Keep,
                };
                match outcome {
                    EditorOutcome::Accept(_) => Save,
                    EditorOutcome::Cancel => Cancel,
                    EditorOutcome::PromptDiscard => PromptDiscard,
                    EditorOutcome::NavigateBack => NavigateBack,
                    EditorOutcome::NavigateForward => NavigateForward,
                    EditorOutcome::NavigateLastEdit => NavigateLastEdit,
                    EditorOutcome::Keep => Keep,
                }
            }
        }
    }
}
#[cfg(test)]
#[path = "source_editor_tests.rs"]
mod source_editor_tests;

#[cfg(test)]
#[path = "source_editor_polish_tests.rs"]
mod source_editor_polish_tests;

#[cfg(test)]
#[path = "w2_editor_fixes_tests.rs"]
mod w2_editor_fixes_tests;

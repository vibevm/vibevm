#![deny(unsafe_code)]

use super::*;
use crate::commands::tree::tui::theme::Theme;
use ratatui_core::{buffer::Buffer, layout::Rect};
use std::{collections::VecDeque, ops::Range};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum EditorAction {
    None,
    Edited(EditDelta),
    SaveRequested,
    CloseRequested,
    FindRequested,
    ReplaceRequested,
    GotoLineRequested,
    LastEditLocationRequested,
    ToggleMinimapRequested,
    Osc52(String),
}

pub(crate) struct TextEditorWidget {
    pub(super) doc: TextDocument,
    pub(super) selections: SelectionSet,
    pub(super) preferred_col: Option<usize>,
    edit_policy: EditPolicy,
    pub(super) reveal_policy: RevealPolicy,
    pub(super) wrap_mode: WrapMode,
    pub(super) tab_width: u16,
    pub(super) block_renderer: Option<Box<dyn BlockRowRenderer>>,
    pub(super) highlight_cursor_line: bool,
    pub(super) paint_caret: bool,
    pub(super) surface_fill: bool,
    pub(super) scroll_subrow: usize,
    pub(super) first_rows: Vec<(u16, usize)>,
    pub(super) scroll_top: usize,
    pub(super) scroll_left: u16,
    pub(super) page_size: usize,
    pub(super) page: super::widget_page::WidgetPage,
    pub(crate) zen_dim: bool,
    pub(super) show_gutter: bool,
    pub(super) show_right_margin: bool,
    pub(super) show_status_bar: bool,
    pub(super) gutter: Box<dyn GutterProvider>,
    pub(super) right_margin: Box<dyn RightMarginProvider>,
    pub(super) projection_rev: u64,
    pub(super) projection: Box<dyn VirtualRowProjection>,
    pub(super) decorations: DecorationRegistry,
    pub(super) layout_cache: LineLayoutCache,
    keymap: Keymap,
    clipboard: ClipboardBridge,
    pub(super) markers: Vec<MarginMarker>,
    pub(super) last_cursor_screen: Option<(u16, u16)>,
    // The document has no history peek. Keep just the extents for permission checks.
    undo_targets: VecDeque<EditDelta>,
    redo_targets: Vec<EditDelta>,
    tracked_version: u64,
    pub(super) clicks: super::clicks::Clicks,
}

impl TextEditorWidget {
    pub(crate) fn new(doc: TextDocument) -> Self {
        Self {
            tracked_version: doc.version(),
            clicks: Default::default(),
            edit_policy: if doc.roundtrip_lossy() {
                EditPolicy::ReadOnly
            } else {
                EditPolicy::Editable
            },
            doc,
            selections: SelectionSet::point(0),
            preferred_col: None,
            highlight_cursor_line: false,
            reveal_policy: RevealPolicy::Cursor,
            wrap_mode: WrapMode::None,
            tab_width: 4,
            block_renderer: None,
            paint_caret: false,
            surface_fill: false,
            scroll_subrow: 0,
            first_rows: Vec::new(),
            scroll_top: 0,
            scroll_left: 0,
            page_size: 20,
            page: Default::default(),
            zen_dim: false,
            show_gutter: true,
            show_right_margin: true,
            show_status_bar: true,
            gutter: Box::new(LineNumberGutter {
                mode: LineNumberMode::Absolute,
            }),
            right_margin: Box::new(OverviewRulerMargin {
                mode: RightMarginMode::Overview,
            }),
            projection_rev: 0,
            projection: Box::new(IdentityProjection),
            decorations: DecorationRegistry::new(),
            layout_cache: LineLayoutCache::new(512),
            keymap: Keymap::default_editor(),
            clipboard: ClipboardBridge::new(ClipboardMode::InternalOnly),
            markers: Vec::new(),
            last_cursor_screen: None,
            undo_targets: VecDeque::new(),
            redo_targets: Vec::new(),
        }
    }
    pub(crate) fn from_str(text: &str) -> Self {
        Self::new(TextDocument::from_str(text, None))
    }
    pub(crate) fn document(&self) -> &TextDocument {
        &self.doc
    }
    pub(crate) fn document_mut(&mut self) -> &mut TextDocument {
        self.layout_cache.invalidate_all();
        &mut self.doc
    }
    pub(crate) fn selections(&self) -> &SelectionSet {
        &self.selections
    }
    pub(crate) fn set_block_renderer(&mut self, renderer: Box<dyn BlockRowRenderer>) {
        self.block_renderer = Some(renderer);
    }
    pub(crate) fn set_highlight_cursor_line(&mut self, enabled: bool) {
        self.highlight_cursor_line = enabled;
    }
    pub(crate) fn set_paint_caret(&mut self, enabled: bool) {
        self.paint_caret = enabled;
    }
    pub(crate) fn set_surface_fill(&mut self, enabled: bool) {
        self.surface_fill = enabled;
    }
    pub(crate) fn scroll_subrow(&self) -> usize {
        self.scroll_subrow
    }
    pub(crate) fn set_scroll_subrow(&mut self, subrow: usize) {
        self.scroll_subrow = subrow;
    }
    pub(crate) fn scroll_top(&self) -> usize {
        self.scroll_top
    }
    pub(crate) fn set_scroll_top(&mut self, vrow: usize) {
        self.scroll_top = vrow;
    }
    pub(crate) fn set_edit_policy(&mut self, policy: EditPolicy) {
        self.edit_policy = policy;
    }
    pub(crate) fn set_reveal_policy(&mut self, policy: RevealPolicy) {
        self.reveal_policy = policy;
        self.layout_cache.invalidate_all();
    }
    pub(crate) fn set_wrap_mode(&mut self, mode: WrapMode) {
        self.wrap_mode = mode;
        self.layout_cache.invalidate_all();
    }
    pub(crate) fn set_projection(&mut self, proj: Box<dyn VirtualRowProjection>) {
        self.projection = proj;
        self.set_projection_revision(self.projection_rev.wrapping_add(1));
    }
    pub(crate) fn set_projection_revision(&mut self, revision: u64) {
        if self.projection_rev != revision {
            self.projection_rev = revision;
            self.layout_cache.invalidate_all();
            self.page.geometry.invalidate_all();
            self.page.goal = None;
        }
    }
    pub(crate) fn set_gutter(&mut self, gutter: Box<dyn GutterProvider>) {
        self.gutter = gutter;
    }
    pub(crate) fn set_right_margin(&mut self, margin: Box<dyn RightMarginProvider>) {
        self.right_margin = margin;
    }
    pub(crate) fn set_chrome(
        &mut self,
        show_gutter: bool,
        show_right_margin: bool,
        show_status_bar: bool,
    ) {
        self.show_gutter = show_gutter;
        self.show_right_margin = show_right_margin;
        self.show_status_bar = show_status_bar;
    }
    pub(crate) fn set_markers(&mut self, markers: Vec<MarginMarker>) {
        self.markers = markers;
    }
    pub(crate) fn set_clipboard_mode(&mut self, mode: ClipboardMode) {
        self.clipboard = ClipboardBridge::new(mode);
    }
    pub(crate) fn decorations_mut(&mut self) -> &mut DecorationRegistry {
        &mut self.decorations
    }
    pub(crate) fn wrap_calls_last_frame(&self) -> usize {
        self.layout_cache.wrap_calls_last_frame()
    }
    pub(crate) fn cursor_screen_pos(&self) -> Option<(u16, u16)> {
        self.last_cursor_screen
    }
    pub(crate) fn position(&self, view_mode: u8) -> EditorPosition {
        let (line, col) = self.doc.line_col(self.selections.primary().head);
        EditorPosition {
            line,
            col,
            scroll_top: self.scroll_top,
            view_mode,
        }
    }
    pub(crate) fn restore_position(&mut self, pos: EditorPosition) {
        let idx = self.doc.line_col_to_char(pos.line, pos.col);
        self.preferred_col = None;
        self.select(Selection::point(idx));
        self.scroll_top = pos.scroll_top;
    }
    pub(crate) fn drag_to(&mut self, area: Rect, x: u16, y: u16, theme: &Theme) -> bool {
        self.click_at(area, x, y, true, theme)
    }
    pub(super) fn select(&mut self, sel: Selection) {
        let old = self.doc.char_to_line(self.selections.primary().head);
        let new = self.doc.char_to_line(sel.head);
        if self.reveal_policy == RevealPolicy::Cursor && old != new {
            self.layout_cache.invalidate_line(old);
            self.layout_cache.invalidate_line(new);
        }
        self.selections = SelectionSet::point(sel.head);
        self.selections.set_primary(sel);
    }
    // KMP keeps only the pattern and prefix lengths across rope chunk boundaries.
    pub(crate) fn search_raw(&self, needle: &str) -> Option<Range<usize>> {
        if needle.is_empty() {
            return Some(0..0);
        }
        let pattern: Vec<_> = needle.chars().collect();
        let mut prefix = vec![0; pattern.len()];
        for i in 1..pattern.len() {
            let mut j = prefix[i - 1];
            while j > 0 && pattern[i] != pattern[j] {
                j = prefix[j - 1];
            }
            prefix[i] = j + usize::from(pattern[i] == pattern[j]);
        }
        let mut j = 0;
        for (i, c) in self.doc.rope().chunks().flat_map(str::chars).enumerate() {
            while j > 0 && c != pattern[j] {
                j = prefix[j - 1];
            }
            j += usize::from(c == pattern[j]);
            if j == pattern.len() {
                return Some(i + 1 - j..i + 1);
            }
        }
        None
    }
    pub(crate) fn selected_raw_text(&self) -> String {
        let r = self.selections.primary().range();
        let len = self.doc.len_chars();
        self.doc
            .rope()
            .slice(r.start.min(len)..r.end.min(len))
            .to_string()
    }
    pub(crate) fn clipboard_paste(&self) -> Option<String> {
        self.clipboard.paste()
    }
    pub(crate) fn handle_key(&mut self, stroke: KeyStroke) -> EditorAction {
        self.keymap
            .resolve(stroke)
            .filter(|cmd| {
                self.page.enabled
                    || !matches!(cmd, EditorCommand::ToggleSpecialChars)
                        && !(matches!(cmd, EditorCommand::ToggleWrap)
                            && matches!(
                                stroke.code,
                                ratatui_crossterm::crossterm::event::KeyCode::F(5)
                            ))
            })
            .map_or(EditorAction::None, |cmd| self.execute(cmd))
    }
    /// Screen y and document line for visible first wraps in the last draw.
    pub(crate) fn first_wrap_rows(&self) -> impl Iterator<Item = (u16, usize)> + '_ {
        self.first_rows.iter().copied()
    }
    pub(crate) fn draw(&mut self, area: Rect, theme: &Theme, buf: &mut Buffer) {
        self.first_rows.clear();
        render::draw_editor(self, area, theme, buf);
    }

    pub(crate) fn execute(&mut self, cmd: EditorCommand) -> EditorAction {
        use EditorCommand::*;
        self.clicks = Default::default();
        self.page.scroll.key();
        if !matches!(
            cmd,
            MoveUp | MoveDown | SelectUp | SelectDown | PageUp | PageDown
        ) {
            self.page.goal = None;
        }
        if self.tracked_version != self.doc.version() {
            self.undo_targets.clear();
            self.redo_targets.clear();
            self.tracked_version = self.doc.version();
            if self.selections.primary().end() > self.doc.len_chars() {
                self.select(Selection::point(self.doc.len_chars()));
            }
        }
        match cmd {
            Save => EditorAction::SaveRequested,
            Close => EditorAction::CloseRequested,
            Find => EditorAction::FindRequested,
            Replace => EditorAction::ReplaceRequested,
            LastEditLocation => EditorAction::LastEditLocationRequested,
            GotoLine => EditorAction::GotoLineRequested,
            ToggleMinimap => EditorAction::ToggleMinimapRequested,
            ToggleWrap => {
                self.toggle_wrap();
                EditorAction::None
            }
            ToggleSpecialChars => {
                self.toggle_special();
                EditorAction::None
            }
            CycleRevealPolicy => {
                self.set_reveal_policy(match self.reveal_policy {
                    RevealPolicy::Cursor => RevealPolicy::AlwaysRevealed,
                    RevealPolicy::AlwaysRevealed => RevealPolicy::NeverReveal,
                    RevealPolicy::NeverReveal => RevealPolicy::Cursor,
                });
                EditorAction::None
            }
            Copy => self.copy().map_or(EditorAction::None, EditorAction::Osc52),
            InsertChar(_) | InsertNewline | InsertTab | Backspace | Delete | DeleteLine
            | DuplicateLine | MoveLineUp | MoveLineDown | Cut | Paste | Undo | Redo => {
                self.edit(cmd)
            }
            _ => {
                self.navigate(cmd);
                EditorAction::None
            }
        }
    }
    fn copy(&mut self) -> Option<String> {
        let sel = self.selections.primary();
        let raw = if sel.is_empty() {
            self.doc
                .rope()
                .line(self.doc.char_to_line(sel.head))
                .to_string()
        } else {
            self.selected_raw_text()
        };
        self.clipboard.copy(&raw)
    }
    // A preserved CRLF is one cursor step, even in a mixed-ending file.
    fn edit(&mut self, cmd: EditorCommand) -> EditorAction {
        use EditorCommand::*;
        let sel = self.selections.primary();
        let mut range = sel.range();
        let doc = &self.doc;
        let (line, col) = doc.line_col(sel.head);
        let first = doc.char_to_line(range.start);
        let last = doc.char_to_line(range.end);
        if !self.edit_policy.can_edit_range(first..last + 1) {
            return EditorAction::None;
        }
        if matches!(cmd, Undo | Redo) {
            return self.replay(cmd == Undo);
        }
        let mut cursor = None;
        let mut text = String::new();
        match cmd {
            InsertChar(c) => text.push(c),
            InsertNewline => text.push('\n'),
            InsertTab => text.push('\t'),
            Paste => {
                let Some(raw) = self.clipboard.paste() else {
                    return EditorAction::None;
                };
                text = clipboard::sanitize_paste(&raw, raw.len());
                if text.is_empty() {
                    return EditorAction::None;
                }
            }
            Backspace if sel.is_empty() => range.start = self.adjacent(range.start, true),
            Delete if sel.is_empty() => range.end = self.adjacent(range.end, false),
            DeleteLine | Cut if cmd == DeleteLine || sel.is_empty() => {
                range = doc.line_to_char(first)..doc.line_to_char(last + 1);
                if last + 1 == doc.len_lines() {
                    range.start = self.adjacent(range.start, true);
                }
            }
            DuplicateLine => {
                let end = doc.line_col_to_char(line, usize::MAX);
                range = end..end;
                text = format!("\n{}", doc.line_text(line));
                cursor = Some(end + 1 + col);
            }
            MoveLineUp | MoveLineDown => {
                let top = if cmd == MoveLineUp {
                    if line == 0 {
                        return EditorAction::None;
                    }
                    line - 1
                } else {
                    line
                };
                if top + 1 >= doc.len_lines() {
                    return EditorAction::None;
                }
                range = doc.line_to_char(top)..doc.line_col_to_char(top + 1, usize::MAX);
                let lower = doc.line_text(top + 1);
                cursor = Some(
                    range.start
                        + col
                        + if line == top {
                            lower.chars().count() + 1
                        } else {
                            0
                        },
                );
                text = format!("{lower}\n{}", doc.line_text(top));
            }
            Backspace | Delete | Cut => {}
            _ => unreachable!(),
        }
        let touched = doc.char_to_line(range.start)..doc.char_to_line(range.end) + 1;
        if !self.edit_policy.can_edit_range(touched) || (range.is_empty() && text.is_empty()) {
            return EditorAction::None;
        }
        let osc = if cmd == Cut { self.copy() } else { None };
        let after =
            SelectionSet::point(cursor.unwrap_or_else(|| range.start + text.chars().count()));
        let delta =
            self.doc
                .replace_range(range, &text, self.selections.clone(), after.clone(), "edit");
        self.redo_targets.clear();
        if self.undo_targets.len() == 1000 {
            self.undo_targets.pop_front();
        }
        self.undo_targets.push_back(delta);
        let action = self.finish_edit(delta, after);
        osc.map_or(action, EditorAction::Osc52)
    }
    fn replay(&mut self, undo: bool) -> EditorAction {
        let target = if undo {
            self.undo_targets
                .back()
                .map(|d| d.start_line..d.new_end_line + 1)
        } else {
            self.redo_targets
                .last()
                .map(|d| d.start_line..d.old_end_line + 1)
        };
        // Unknown history (e.g. supplied by a host) is safe only in unrestricted mode.
        if !target.map_or(self.edit_policy == EditPolicy::Editable, |r| {
            self.edit_policy.can_edit_range(r)
        }) {
            return EditorAction::None;
        }
        let result = if undo {
            self.doc.undo()
        } else {
            self.doc.redo()
        };
        let Some((delta, after)) = result else {
            return EditorAction::None;
        };
        if undo {
            self.undo_targets.pop_back();
            self.redo_targets.push(EditDelta {
                old_end_line: delta.new_end_line,
                new_end_line: delta.old_end_line,
                old_char_len: delta.new_char_len,
                new_char_len: delta.old_char_len,
                ..delta
            });
        } else {
            self.redo_targets.pop();
            self.undo_targets.push_back(delta);
        }
        self.finish_edit(delta, after)
    }
    fn finish_edit(&mut self, delta: EditDelta, after: SelectionSet) -> EditorAction {
        self.layout_cache.invalidate_delta(delta);
        self.edit_policy.shift_after_delta(delta);
        self.selections = after;
        self.preferred_col = None;
        self.tracked_version = self.doc.version();
        EditorAction::Edited(delta)
    }
}

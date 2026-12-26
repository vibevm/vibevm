#![deny(unsafe_code)]
//! Shared, source-independent diff. Hosts own jobs, persistence and mutations.
#![allow(
    dead_code,
    reason = "Shared API consumed incrementally by the migrating diff surfaces"
)]
pub(crate) mod blame;
pub(crate) mod intraline;
mod layout;
mod model;
mod myers;
mod palette;
mod render;
mod render_sbs;
pub(crate) mod syntax;
#[cfg(test)]
mod tests;

pub use super::super::settings::ui_prefs::{DiffPrefs, DiffViewMode, WhitespaceMode};
use super::super::theme::{SyntaxToken, Theme, Tier};
use super::system::{
    cursor::{CursorState, paint_row_bg},
    empty::EmptyState,
};
use crate::commands::tg_i18n::UiLang;
pub use layout::*;
pub use model::*;
use palette::DiffPalette;
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Modifier, Style},
};
pub(crate) use render::LinePainter;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HunkNavOutcome {
    Moved,
    BoundaryNextFile,
    BoundaryPrevFile,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffHit {
    Row(usize),
    Hunk(usize),
    Line(Coordinates),
    Fold(usize),
    ShowAnyway,
}

pub struct DiffViewState {
    pub(crate) summary: Option<ComparisonSummary>,
    source: DiffLimitState,
    pub projection: DiffProjection,
    wrap_width: Option<u16>,
    segments: Vec<[std::ops::Range<usize>; 2]>,
    pub prefs: DiffPrefs,
    pub layout: DiffLayout,
    pub cursor: usize,
    pub scroll: usize,
    pub pan: usize,
    pub blame_enabled: bool,
    pub blame_rows: Vec<Option<blame::BlameGutterRow>>,
    pub blame_side_is_old: bool,
    pub blame_notice: Option<String>,
    blame_hidden: bool,
    area: Rect,
    folds: FoldableContext,
    overlay: Option<SelectionOverlay>,
    words: intraline::WordCache,
    syntax: syntax::SyntaxCache,
}
impl DiffViewState {
    pub fn new(source: DiffLimitState, mut prefs: DiffPrefs, path: Option<&Path>) -> Self {
        prefs.context_lines = prefs.context_lines.min(50);
        let mut view = Self {
            summary: None,
            source,
            projection: DiffProjection::default(),
            wrap_width: None,
            segments: vec![],
            prefs,
            layout: DiffLayout::UnifiedCompact,
            cursor: 0,
            scroll: 0,
            pan: 0,
            blame_enabled: false,
            blame_rows: Vec::new(),
            blame_side_is_old: true,
            blame_notice: None,
            blame_hidden: false,
            area: Rect::default(),
            folds: FoldableContext::default(),
            overlay: None,
            words: Default::default(),
            syntax: Default::default(),
        };
        if let Some(doc) = view.document() {
            view.prefs.whitespace = doc.whitespace;
        }
        if let (Some(path), Some(doc)) = (path, view.document()) {
            view.syntax = syntax::SyntaxCache::new(path, doc);
        }
        view.project();
        view
    }
    pub fn source(&self) -> &DiffLimitState {
        &self.source
    }
    pub fn document(&self) -> Option<&DiffDocument> {
        if let DiffLimitState::Ready(doc) = &self.source {
            Some(doc)
        } else {
            None
        }
    }
    pub fn attach_selection_overlay(&mut self, overlay: SelectionOverlay) {
        self.overlay = Some(overlay);
    }
    pub fn detach_selection_overlay(&mut self) {
        self.overlay = None;
    }
    pub fn selection_overlay(&self) -> Option<&SelectionOverlay> {
        self.overlay.as_ref()
    }
    pub fn set_viewport(&mut self, area: Rect) {
        self.area = area;
        let layout = DiffLayout::for_width(area.width, self.prefs.view_mode);
        if layout != self.layout || self.wrap_width != self.code_width(layout) {
            self.layout = layout;
            self.project();
        } else {
            self.ensure_visible();
        }
    }
    fn code_width(&self, layout: DiffLayout) -> Option<u16> {
        if !self.prefs.wrap || self.area.width == 0 {
            return None;
        }
        let checks = if self
            .overlay
            .as_ref()
            .is_some_and(|o| o.hunks.values().any(|h| h.expanded))
        {
            4
        } else {
            0
        };
        let blame = if self.blame_enabled {
            layout.blame_width(self.area.width, checks)
        } else {
            0
        };
        Some(
            layout
                .code_each(
                    self.area
                        .width
                        .saturating_sub(checks + blame + u16::from(blame > 0)),
                )
                .max(1),
        )
    }
    fn project(&mut self) {
        let Some(doc) = self.document() else { return };
        let mut next =
            DiffProjection::build(doc, self.layout, self.prefs.context_lines, &self.folds);
        let width = self.code_width(self.layout);
        let segments = width.map(|width| next.wrap(doc, width)).unwrap_or_default();
        self.wrap_width = width;
        self.segments = segments;
        if let Some(row) = self.projection.rows.get(self.cursor)
            && let Some(i) = next.rows.iter().position(|other| match (row, other) {
                (
                    DiffRow::CodePair {
                        row_id: a,
                        new_idx: x,
                        ..
                    },
                    DiffRow::CodePair {
                        row_id: b,
                        new_idx: y,
                        ..
                    },
                ) => a == b && (self.layout.split() || x == y),
                (DiffRow::Fold { start: a, .. }, DiffRow::Fold { start: b, .. }) => a == b,
                _ => row == other,
            })
        {
            self.cursor = i;
        }
        self.projection = next;
        self.ensure_visible();
    }
    fn ensure_visible(&mut self) {
        let len = self.projection.rows.len();
        let height = usize::from(self.area.height.max(1));
        self.cursor = self.cursor.min(len.saturating_sub(1));
        self.scroll = self
            .scroll
            .min(self.cursor)
            .min(len.saturating_sub(height))
            .max((self.cursor + 1).saturating_sub(height));
    }
    fn go(&mut self, i: usize) {
        self.cursor = i;
        self.ensure_visible();
    }
    pub fn up(&mut self) {
        self.go(self.cursor.saturating_sub(1));
    }
    pub fn down(&mut self) {
        self.go(self.cursor.saturating_add(1));
    }
    pub fn home(&mut self) {
        self.go(0);
    }
    pub fn end(&mut self) {
        self.go(self.projection.rows.len());
    }
    pub fn page_up(&mut self) {
        self.go(self.cursor.saturating_sub(self.area.height.max(1) as usize));
    }
    pub fn page_down(&mut self) {
        self.go(self.cursor.saturating_add(self.area.height.max(1) as usize));
    }
    pub fn pan_left(&mut self) {
        self.pan = self.pan.saturating_sub(4);
    }
    pub fn pan_right(&mut self) {
        self.pan = self.pan.saturating_add(4);
    }
    pub fn wheel(&mut self, delta: isize) {
        let height = usize::from(self.area.height.max(1));
        self.scroll = self
            .scroll
            .saturating_add_signed(delta)
            .min(self.projection.rows.len().saturating_sub(height));
        self.go(self.cursor.clamp(self.scroll, self.scroll + height - 1));
    }
    pub fn next_hunk(&mut self) -> HunkNavOutcome {
        if let Some((i, _)) = self
            .projection
            .rows
            .iter()
            .enumerate()
            .skip(self.cursor + 1)
            .find(|(_, r)| matches!(r, DiffRow::HunkHeader(_)))
        {
            self.go(i);
            HunkNavOutcome::Moved
        } else {
            HunkNavOutcome::BoundaryNextFile
        }
    }
    pub fn prev_hunk(&mut self) -> HunkNavOutcome {
        if let Some(i) = self
            .projection
            .rows
            .iter()
            .take(self.cursor)
            .rposition(|r| matches!(r, DiffRow::HunkHeader(_)))
        {
            self.go(i);
            HunkNavOutcome::Moved
        } else {
            HunkNavOutcome::BoundaryPrevFile
        }
    }
    pub fn current_right_line(&self) -> Option<usize> {
        let doc = self.document()?;
        match *self.projection.rows.get(self.cursor)? {
            DiffRow::CodePair { new_idx, .. } => new_idx.map(|i| doc.new[i].number),
            DiffRow::HunkHeader(i) => Some(doc.changes[i].start_new.max(1)),
            DiffRow::Fold { block, .. } => Some(block.start_new.max(1)),
        }
    }
    pub fn toggle_fold(&mut self) -> bool {
        let Some(&DiffRow::Fold { start, .. }) = self.projection.rows.get(self.cursor) else {
            return false;
        };
        if !self.folds.expanded.remove(&start) {
            self.folds.expanded.insert(start);
        }
        self.project();
        true
    }
    pub fn toggle_all_folds(&mut self) {
        let mut starts = vec![];
        let mut expand = false;
        for row in &self.projection.rows {
            if let DiffRow::Fold { start, block } = row {
                starts.push(*start);
                expand |= !block.expanded;
            }
        }
        self.folds.expanded.clear();
        if expand {
            self.folds.expanded.extend(starts);
        }
        self.project();
    }
    pub fn adjust_context(&mut self, delta: isize) {
        self.prefs.context_lines = self
            .prefs
            .context_lines
            .saturating_add_signed(delta)
            .min(50);
        self.project();
    }
    pub fn toggle_word_diff(&mut self) {
        self.prefs.word_diff = !self.prefs.word_diff;
    }
    /// Request this mode from the source worker; do not recompute in draw.
    pub fn next_whitespace(&self) -> WhitespaceMode {
        use WhitespaceMode::*;
        match self.prefs.whitespace {
            None => Trailing,
            Trailing => All,
            All => BlankLines,
            BlankLines => None,
        }
    }
    pub fn toggle_mode(
        &mut self,
        _outer: u16,
        supports_zoom: bool,
        lang: UiLang,
    ) -> Option<String> {
        let inner = self.area.width;
        if inner < 80 {
            let hint = if supports_zoom {
                lang.tr(". f — full screen", ". f — во весь экран")
            } else {
                ""
            };
            return Some(match lang {
                UiLang::Ru => {
                    format!("Вид «рядом» не помещается: нужно 80 колонок, здесь {inner}{hint}")
                }
                UiLang::En => {
                    format!("Side-by-side does not fit: needs 80 cols, have {inner}{hint}")
                }
            });
        }
        self.prefs.view_mode = if self.layout.split() {
            DiffViewMode::Unified
        } else {
            DiffViewMode::SideBySide
        };
        self.set_viewport(self.area);
        self.update_blame_notice(lang);
        None
    }
    pub fn click(&mut self, x: u16, y: u16) -> Option<DiffHit> {
        if !self.area.contains((x, y).into()) {
            return None;
        }
        if matches!(
            self.source,
            DiffLimitState::TooLarge {
                hard_capped: false,
                ..
            }
        ) {
            return Some(DiffHit::ShowAnyway);
        }
        let i = self.scroll + (y - self.area.y) as usize;
        let row = *self.projection.rows.get(i)?;
        self.go(i);
        if matches!(row, DiffRow::Fold { .. }) {
            self.toggle_fold();
            return Some(DiffHit::Fold(i));
        }
        if x - self.area.x < 4
            && let Some((_, hit)) = self.checkbox(row)
        {
            return Some(hit);
        }
        Some(DiffHit::Row(i))
    }
    fn checkbox(&self, row: DiffRow) -> Option<(&'static str, DiffHit)> {
        let overlay = self.overlay.as_ref()?;
        let doc = self.document()?;
        match row {
            DiffRow::HunkHeader(i) => Some((
                match overlay.hunks.get(&i)?.state {
                    CheckState::None => "[ ] ",
                    CheckState::Partial => "[-] ",
                    CheckState::All => "[x] ",
                },
                DiffHit::Hunk(i),
            )),
            DiffRow::CodePair {
                old_idx,
                new_idx,
                kind,
                row_id,
            } if kind != DiffKind::Context => {
                let coord = doc.coordinates(Pair {
                    old_idx,
                    new_idx,
                    kind,
                });
                let both = doc.coordinates(doc.pairs[row_id]);
                let block = doc.changes.partition_point(|c| c.pairs.end <= row_id);
                if overlay.hunks.get(&block).is_some_and(|h| !h.expanded) {
                    return None;
                }
                let key = [coord, both, (None, coord.1), (coord.0, None)]
                    .into_iter()
                    .find(|k| *k != (None, None) && overlay.lines.contains_key(k))?;
                Some((
                    if overlay.lines[&key].0 {
                        "[x] "
                    } else {
                        "[ ] "
                    },
                    DiffHit::Line(key),
                ))
            }
            _ => None,
        }
    }
}

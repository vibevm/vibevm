#![deny(unsafe_code)]
//! Source review is a projection over the live rope. Original uses a separate base rope.
use super::super::diff::{WhitespaceMode, intraline::paired_changed};
use super::{
    decorations::DecorationLayer,
    wrap::{LaidOutLine, VisualRow},
    *,
};
use crate::commands::tree::tui::theme::{Theme, Tier};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Modifier, Style},
};
use ropey::Rope;
use smallvec::SmallVec;
use std::{collections::BTreeMap, ops::Range};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum ReviewViewMode {
    #[default]
    Final,
    Review,
    Original,
}

pub(crate) fn base_line_number_digits(base_lines: usize, buffer_lines: usize) -> u16 {
    1 + base_lines.max(buffer_lines).max(1).ilog10() as u16
}

#[derive(Default)]
pub(crate) struct ReviewDecorations(pub(super) BTreeMap<usize, Vec<DecorationSpan>>);
impl DecorationProvider for ReviewDecorations {
    fn decorate_line(
        &self,
        _: &Rope,
        line: usize,
        _: &Theme,
        out: &mut SmallVec<[DecorationSpan; 8]>,
    ) {
        if let Some(spans) = self.0.get(&line) {
            out.extend(spans.iter().cloned());
        }
    }
}
#[derive(Default)]
pub(crate) struct BlockRenderer(BTreeMap<u64, Vec<VisualRow>>);
impl BlockRowRenderer for BlockRenderer {
    fn render_block_row(
        &self,
        _: usize,
        id: u64,
        index: usize,
        area: Rect,
        theme: &Theme,
        buf: &mut Buffer,
    ) {
        if let Some(row) = self.0.get(&id).and_then(|rows| rows.get(index)) {
            render::paint_row(buf, area, row, 0, 0..0, theme, None);
        }
    }
}
#[derive(Default)]
pub(crate) struct ReviewProjection {
    pub decorations: ReviewDecorations,
    pub projection: FillerMapProjection,
    pub renderer: BlockRenderer,
}
impl ReviewProjection {
    pub(crate) fn top(w: &TextEditorWidget) -> usize {
        w.projection
            .nearest_doc_line(w.doc.len_lines(), w.scroll_top)
            .unwrap_or(0)
    }
    pub(crate) fn install(self, w: &mut TextEditorWidget) {
        let n = w.doc.len_lines();
        let line = w.projection.nearest_doc_line(n, w.scroll_top).unwrap_or(0);
        w.scroll_top = self.projection.doc_line_to_vrow(n, line);
        w.scroll_subrow = 0;
        w.decorations.review = (!self.decorations.0.is_empty()).then_some(self.decorations);
        w.set_projection(Box::new(self.projection));
        w.set_block_renderer(Box::new(self.renderer));
    }
}

struct Ink {
    added: Style,
    deleted: Style,
    ascii: bool,
}
impl Ink {
    fn new(theme: &Theme) -> Self {
        let strike = Style::new().add_modifier(Modifier::CROSSED_OUT);
        let (added, deleted) = match theme.tier() {
            Tier::T0 => (Style::new(), Style::new()),
            Tier::T1 => (Style::new().add_modifier(Modifier::UNDERLINED), strike),
            _ => (
                Style::new().bg(theme.diff_added_bg()),
                theme
                    .diff_removed_sign()
                    .bg(theme.diff_removed_bg())
                    .add_modifier(Modifier::CROSSED_OUT),
            ),
        };
        Self {
            added,
            deleted,
            ascii: theme.tier() == Tier::T0,
        }
    }
    fn deleted_text(&self, old: &str) -> String {
        if self.ascii {
            format!("[-{old}-]")
        } else {
            old.to_owned()
        }
    }
    fn inline(&self, spans: &mut Vec<DecorationSpan>, r: Range<usize>, old: &str) {
        let mut emit = |char_range, kind, layer: DecorationLayer| {
            spans.push(DecorationSpan {
                char_range,
                kind,
                priority: layer.default_priority(),
                action: None,
                diagnostic: None,
                reveal_range: None,
            })
        };
        let marker = |text, order| DecorationKind::Insert {
            text,
            style: if order == 1 { self.deleted } else { self.added },
            order,
        };
        if !old.is_empty() {
            emit(
                r.start..r.start,
                marker(self.deleted_text(old), 1),
                DecorationLayer::ReviewDelete,
            );
        }
        if !r.is_empty() {
            if self.ascii {
                emit(
                    r.start..r.start,
                    marker("{+".into(), 2),
                    DecorationLayer::ReviewInsert,
                );
                emit(
                    r.end..r.end,
                    marker("+}".into(), 0),
                    DecorationLayer::ReviewInsert,
                );
            } else {
                emit(
                    r,
                    DecorationKind::Style(self.added),
                    DecorationLayer::ReviewInsert,
                );
            }
        }
    }
}

/// Line-local scalar ranges, supplied only for matching versions and language
/// with trustworthy lexical boundaries (not coalesced highlight bands).
type LexicalRuns<'a> = &'a dyn Fn(usize) -> Vec<Range<usize>>;
fn byte_runs(text: &str, line: usize, runs: Option<LexicalRuns<'_>>) -> Option<Vec<Range<usize>>> {
    let ranges = runs?(line);
    let bytes: Vec<_> = text
        .char_indices()
        .map(|(i, _)| i)
        .chain([text.len()])
        .collect();
    ranges
        .into_iter()
        .map(|r| Some(*bytes.get(r.start)?..*bytes.get(r.end)?))
        .collect()
}

pub(crate) struct ReviewProjectionBuilder<'a> {
    map: &'a LineMap,
    old: &'a str,
    new: &'a str,
    mode: ReviewViewMode,
    ink: Ink,
    width: u16,
    tab: u16,
    marks: bool,
    old_runs: Option<LexicalRuns<'a>>,
    new_runs: Option<LexicalRuns<'a>>,
}
impl<'a> ReviewProjectionBuilder<'a> {
    pub(crate) fn new(
        map: &'a LineMap,
        old: &'a str,
        new: &'a str,
        mode: ReviewViewMode,
        theme: &Theme,
        text_width: u16,
    ) -> Self {
        Self {
            map,
            old,
            new,
            mode,
            ink: Ink::new(theme),
            width: text_width,
            tab: 4,
            marks: false,
            old_runs: None,
            new_runs: None,
        }
    }
    pub(crate) fn with_syntax_runs(mut self, old: LexicalRuns<'a>, new: LexicalRuns<'a>) -> Self {
        self.old_runs = Some(old);
        self.new_runs = Some(new);
        self
    }
    pub(crate) fn with_layout(mut self, tab_width: u16, show_hidden: bool) -> Self {
        self.tab = tab_width;
        self.marks = show_hidden;
        self
    }
    fn pair(&self, out: &mut Vec<DecorationSpan>, a: usize, b: usize, old: &str, new: &str) {
        let old_runs = byte_runs(old, a, self.old_runs);
        let new_runs = byte_runs(new, b, self.new_runs);
        let mut changes = paired_changed(
            old,
            new,
            WhitespaceMode::None,
            old_runs.as_deref(),
            new_runs.as_deref(),
        );
        // Class tokens can separate a mark from its base. In that case redo
        // the pair on whole clusters so neither side paints a detached mark.
        let boundaries = |t: &str| {
            t.grapheme_indices(true)
                .map(|(i, g)| i..i + g.len())
                .collect::<Vec<_>>()
        };
        if !old.is_ascii() || !new.is_ascii() {
            let x = boundaries(old);
            let y = boundaries(new);
            let splits = |ranges: &[Range<usize>], p: usize| {
                p != 0 && ranges.binary_search_by_key(&p, |r| r.end).is_err()
            };
            if changes.iter().any(|c| {
                splits(&x, c.old_bytes.start)
                    || splits(&x, c.old_bytes.end)
                    || splits(&y, c.new_bytes.start)
                    || splits(&y, c.new_bytes.end)
            }) {
                changes = paired_changed(old, new, WhitespaceMode::None, Some(&x), Some(&y));
            }
        }
        let mut prev = 0;
        let mut col = 0;
        for c in changes {
            col += new[prev..c.new_bytes.start].chars().count();
            prev = c.new_bytes.end;
            let end = col + new[c.new_bytes].chars().count();
            self.ink.inline(out, col..end, &old[c.old_bytes]);
            col = end;
        }
    }
    pub(crate) fn build(self) -> ReviewProjection {
        let mut result = ReviewProjection::default();
        if self.mode != ReviewViewMode::Review {
            return result;
        }
        let old: Vec<_> = self.old.lines().collect();
        let new: Vec<_> = self.new.lines().collect();
        let mut inserts = vec![];
        for h in self.map.hunks.iter().filter(|h| !h.stale) {
            if h.old_lines.end > old.len() || h.new_lines.end > new.len() {
                continue;
            }
            for b in h.new_lines.clone() {
                let spans = result.decorations.0.entry(b).or_default();
                if let Some(a) = self.map.new_to_old(b).filter(|a| h.old_lines.contains(a)) {
                    self.pair(spans, a, b, old[a], new[b]);
                } else {
                    self.ink.inline(spans, 0..new[b].chars().count(), "");
                }
            }
            let mut anchor = h.new_lines.start;
            for a in h.old_lines.clone() {
                if let Some(b) = self.map.old_to_new(a).filter(|b| h.new_lines.contains(b)) {
                    anchor = b + 1;
                    continue;
                }
                let text = self.ink.deleted_text(old[a]);
                let indent = text.chars().take_while(|c| c.is_whitespace()).count();
                let indent_style = (indent > 0).then_some(DecorationSpan {
                    char_range: 0..indent,
                    kind: DecorationKind::Style(
                        Style::new().remove_modifier(Modifier::CROSSED_OUT),
                    ),
                    priority: DecorationLayer::ReviewDelete.default_priority(),
                    action: None,
                    diagnostic: None,
                    reveal_range: None,
                });
                let layout = LaidOutLine::build_page(
                    &text,
                    indent_style.as_slice(),
                    RevealPolicy::NeverReveal,
                    &[],
                    WrapMode::Word,
                    self.width,
                    self.tab,
                    self.ink.deleted,
                    Some(self.marks),
                );
                let block_id = a as u64;
                let owner_line = anchor.min(new.len().saturating_sub(1));
                let rows = (0..layout.rows.len())
                    .map(|row_index| VirtualRow::BlockRow {
                        owner_line,
                        block_id,
                        row_index,
                    })
                    .collect();
                result.renderer.0.insert(block_id, layout.rows);
                inserts.push(VirtualInsert {
                    after_line: anchor.checked_sub(1),
                    rows,
                });
            }
        }
        result.projection = FillerMapProjection::new(inserts);
        result
    }
}
#[cfg(test)]
#[path = "review_projection_tests.rs"]
mod tests;

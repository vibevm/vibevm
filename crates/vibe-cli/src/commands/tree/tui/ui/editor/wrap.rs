//! Grapheme-preserving layout of one decorated logical line.
#![deny(unsafe_code)]

use std::{cmp::Reverse, collections::BTreeMap, ops::Range};

use ratatui_core::style::Style;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use super::decorations::{DecorationKind, DecorationSpan, RevealPolicy};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum WrapMode {
    None,
    Word,
    Char,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct VisualCell {
    pub(crate) grapheme: String,
    pub(crate) width: u16,
    pub(crate) style: Style,
    pub(crate) raw_char_start: usize,
    pub(crate) raw_char_end: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct VisualRow {
    pub(crate) cells: Vec<VisualCell>,
    pub(crate) width: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LaidOutLine {
    pub(crate) rows: Vec<VisualRow>,
    pub(crate) raw_char_len: usize,
}

fn collapsed_spans<'a>(
    spans: &'a [DecorationSpan],
    len: usize,
    policy: RevealPolicy,
    active: &[Range<usize>],
) -> BTreeMap<usize, &'a DecorationSpan> {
    let mut accepted: BTreeMap<usize, &DecorationSpan> = BTreeMap::new();
    if policy == RevealPolicy::AlwaysRevealed {
        return accepted;
    }
    let mut candidates: Vec<_> = spans
        .iter()
        .filter(|s| {
            if matches!(s.kind, DecorationKind::Style(_))
                || s.char_range.is_empty()
                || s.char_range.end > len
            {
                return false;
            }
            let reveal = s.reveal_range.as_ref().unwrap_or(&s.char_range);
            policy == RevealPolicy::NeverReveal
                || !active.iter().any(|r| {
                    if r.start == r.end {
                        reveal.start <= r.start && r.start <= reveal.end
                    } else {
                        r.start < reveal.end && reveal.start < r.end
                    }
                })
        })
        .collect();
    candidates.sort_by_key(|s| (Reverse(s.priority), s.char_range.start));
    for span in candidates {
        let range = &span.char_range;
        // Accepted ranges are disjoint, so only the last start before end can conflict.
        if accepted
            .range(..range.end)
            .next_back()
            .is_some_and(|(_, prev)| prev.char_range.end > range.start)
        {
            continue;
        }
        accepted.insert(range.start, span);
    }
    accepted
}

impl LaidOutLine {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn build(
        line_text: &str,
        spans: &[DecorationSpan],
        policy: RevealPolicy,
        active_ranges: &[Range<usize>],
        wrap: WrapMode,
        max_width: u16,
        tab_width: u16,
        base_style: Style,
    ) -> Self {
        let clean = line_text
            .strip_suffix("\r\n")
            .or_else(|| line_text.strip_suffix('\n'))
            .unwrap_or(line_text);
        let raw_char_len = clean.chars().count();
        let mut collapsed = collapsed_spans(spans, raw_char_len, policy, active_ranges);
        let mut styles: Vec<_> = spans
            .iter()
            .filter_map(|s| match s.kind {
                DecorationKind::Style(style) => Some((s, style)),
                _ => None,
            })
            .collect();
        styles.sort_by_key(|(s, _)| s.priority);
        let style_at = |start: usize, mut style: Style, above: Option<u8>| {
            for (span, patch) in &styles {
                if span.char_range.contains(&start) && above.is_none_or(|p| span.priority > p) {
                    style = style.patch(*patch);
                }
            }
            style
        };

        let mut cells = Vec::new();
        let mut offset = 0;
        let mut skip_until = 0;
        let mut column = 0usize;
        let tab = usize::from(tab_width.max(1));
        for g in clean.graphemes(true) {
            let start = offset;
            offset += g.chars().count();
            if start < skip_until {
                continue;
            }
            if let Some(span) = collapsed.remove(&start) {
                skip_until = span.char_range.end;
                if let DecorationKind::Replace { text, style } = &span.kind {
                    let style = style_at(start, base_style.patch(*style), Some(span.priority));
                    for replacement in text.graphemes(true) {
                        let width = replacement.width().max(1);
                        cells.push(VisualCell {
                            grapheme: replacement.to_owned(),
                            width: width as u16,
                            style,
                            raw_char_start: start,
                            raw_char_end: skip_until,
                        });
                        column += width;
                    }
                }
                continue;
            }
            let (grapheme, width) = if g == "\t" {
                let spaces = tab - column % tab;
                (" ".repeat(spaces), spaces)
            } else {
                (g.to_owned(), g.width())
            };
            cells.push(VisualCell {
                grapheme,
                width: width as u16,
                style: style_at(start, base_style, None),
                raw_char_start: start,
                raw_char_end: offset,
            });
            column += width;
        }
        Self {
            rows: wrap_cells(cells, wrap, max_width.max(1)),
            raw_char_len,
        }
    }

    pub(crate) fn raw_to_visual(&self, raw_char: usize) -> (usize, u16) {
        for (index, row) in self.rows.iter().enumerate() {
            let mut x = 0u16;
            for cell in &row.cells {
                if raw_char < cell.raw_char_end {
                    return (index, x);
                }
                x = x.saturating_add(cell.width);
            }
        }
        let last = self.rows.len() - 1;
        (last, self.rows[last].width)
    }

    pub(crate) fn visual_to_raw(&self, row: usize, col: u16) -> usize {
        let last = self.rows.len() - 1;
        let cells = &self.rows[row.min(last)].cells;
        let mut x = 0usize;
        for cell in cells {
            if usize::from(col) < x + usize::from(cell.width.max(1)) {
                return cell.raw_char_start;
            }
            x += usize::from(cell.width);
        }
        if row >= last {
            self.raw_char_len
        } else {
            cells.last().map_or(self.raw_char_len, |c| c.raw_char_end)
        }
    }
}

fn wrap_cells(cells: Vec<VisualCell>, mode: WrapMode, limit: u16) -> Vec<VisualRow> {
    if mode == WrapMode::None {
        let width = cells.iter().fold(0u16, |w, c| w.saturating_add(c.width));
        return vec![VisualRow { cells, width }];
    }
    let mut rows = Vec::new();
    let mut row = VisualRow::default();
    let mut word_break = None;
    for cell in cells {
        while !row.cells.is_empty()
            && u32::from(row.width) + u32::from(cell.width) > u32::from(limit)
        {
            if let Some((at, width)) = word_break.take() {
                let suffix = row.cells.split_off(at);
                let remaining = row.width - width;
                row.width = width;
                rows.push(row);
                row = VisualRow {
                    cells: suffix,
                    width: remaining,
                };
            } else {
                rows.push(std::mem::take(&mut row));
            }
        }
        row.width = row.width.saturating_add(cell.width);
        if mode == WrapMode::Word && !row.cells.is_empty() && cell.grapheme.trim().is_empty() {
            word_break = Some((row.cells.len() + 1, row.width));
        }
        row.cells.push(cell);
    }
    rows.push(row);
    rows
}

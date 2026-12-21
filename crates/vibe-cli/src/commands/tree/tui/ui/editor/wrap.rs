#![deny(unsafe_code)]
//! Grapheme-preserving layout of one decorated logical line.

use std::{cmp::Reverse, collections::BTreeMap, ops::Range};

use ratatui_core::style::Style;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use super::super::editor_chrome::{contribution::WrapPolicy, marks::Mark, wrap_rules};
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
    pub(crate) indent: u16,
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
            if matches!(
                s.kind,
                DecorationKind::Style(_) | DecorationKind::Insert { .. }
            ) || s.char_range.is_empty()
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
        Self::build_page(
            line_text,
            spans,
            policy,
            active_ranges,
            wrap,
            max_width,
            tab_width,
            base_style,
            None,
        )
    }
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn build_page(
        line_text: &str,
        spans: &[DecorationSpan],
        policy: RevealPolicy,
        active_ranges: &[Range<usize>],
        wrap: WrapMode,
        max_width: u16,
        tab_width: u16,
        base_style: Style,
        show_hidden: Option<bool>,
    ) -> Self {
        let clean = line_text
            .strip_suffix("\r\n")
            .or_else(|| line_text.strip_suffix('\n'))
            .unwrap_or(line_text);
        let raw_char_len = clean.chars().count();
        let mut inserts: Vec<_> = spans
            .iter()
            .filter_map(|s| {
                let DecorationKind::Insert { text, style, order } = &s.kind else {
                    return None;
                };
                let p = s.char_range.start;
                (p == s.char_range.end && p <= raw_char_len).then_some((p, *order, text, *style))
            })
            .collect();
        let mut collapsed = collapsed_spans(spans, raw_char_len, policy, active_ranges);
        if !inserts.is_empty() {
            let mut exposed = vec![0];
            let mut p = 0;
            for g in clean.graphemes(true) {
                p += g.chars().count();
                if collapsed
                    .range(..p)
                    .next_back()
                    .is_none_or(|(_, s)| s.char_range.end <= p)
                {
                    exposed.push(p);
                }
            }
            for (p, ..) in &mut inserts {
                if let Err(i) = exposed.binary_search(p) {
                    let (l, r) = (exposed[i - 1], exposed[i]);
                    *p = if *p - l < r - *p { l } else { r };
                }
            }
            inserts.sort_by_key(|&(p, order, ..)| (p, order));
        }
        let mut inserts = inserts.into_iter().peekable();
        let style_at =
            |start, base, above| super::decorations::resolve_style(spans, start, base, above);
        let mut cells = Vec::new();
        let mut offset = 0;
        let mut skip_until = 0;
        let mut column = 0usize;
        let tab = usize::from(tab_width.max(1));
        // Split joined controls only when they occupy a visible cell.
        let mut rest = clean;
        loop {
            while let Some((p, _, text, style)) = inserts.next_if(|i| i.0 == offset) {
                for g in text.graphemes(true) {
                    let (grapheme, width) = if g == "\t" {
                        let n = tab - column % tab;
                        (" ".repeat(n), n)
                    } else {
                        (g.to_owned(), g.width())
                    };
                    cells.push(VisualCell {
                        grapheme,
                        width: width as u16,
                        style,
                        raw_char_start: p,
                        raw_char_end: p,
                    });
                    column += width;
                }
            }
            if rest.is_empty() {
                break;
            }

            let cluster = rest.graphemes(true).next().unwrap();
            let split = if show_hidden == Some(true) {
                cluster
                    .char_indices()
                    .find(|(_, c)| matches!(Mark::of(*c), Some(Mark::ZeroWidth)))
                    .map(|(i, c)| if i == 0 { c.len_utf8() } else { i })
            } else {
                None
            };
            let (g, tail) = rest.split_at(split.unwrap_or(cluster.len()));
            rest = tail;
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
                let width = match (show_hidden, Mark::of(g.chars().next().unwrap())) {
                    (Some(_), Some(Mark::Control(_))) => 2,
                    (Some(_), Some(Mark::Bidi))
                    | (Some(true), Some(Mark::ZeroWidth | Mark::SoftHyphen)) => 1,
                    _ => g.width(),
                };
                (g.to_owned(), width)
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
            rows: if show_hidden.is_some() && wrap == WrapMode::Word {
                code_rows(cells, max_width.max(1), tab_width)
            } else {
                wrap_cells(cells, wrap, max_width.max(1))
            },
            raw_char_len,
        }
    }

    pub(crate) fn raw_to_visual(&self, raw_char: usize) -> (usize, u16) {
        for (index, row) in self.rows.iter().enumerate() {
            let mut x = row.indent;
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
        let mut x = usize::from(self.rows[row.min(last)].indent);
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
        return vec![VisualRow {
            cells,
            width,
            indent: 0,
        }];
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
                    indent: 0,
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

// The break stream has display widths, but keeps glue and discretionary
// breaks. Its byte boundaries map back to whole cells, never into a tab.
fn code_rows(cells: Vec<VisualCell>, width: u16, tab: u16) -> Vec<VisualRow> {
    if cells.is_empty() {
        return vec![VisualRow::default()];
    }
    let leading = cells
        .iter()
        .take_while(|c| c.grapheme.starts_with(" "))
        .fold(0u16, |n, c| n.saturating_add(c.width));
    let policy = WrapPolicy::Code {
        continuation_indent: leading.saturating_add(tab).min(width / 2),
    };
    let mut stream = String::new();
    let mut ends = Vec::with_capacity(cells.len());
    for c in &cells {
        let ch = c.grapheme.chars().next().unwrap();
        match Mark::of(ch) {
            Some(Mark::Bidi) => stream.push('X'),
            // A single wide grapheme prevents splitting the two-cell caret label.
            Some(Mark::Control(_)) => stream.push('\u{3000}'),
            Some(Mark::ZeroWidth) if c.width > 0 => {
                stream.push_str(if wrap_rules::is_no_break(ch) {
                    "\u{a0}"
                } else {
                    "!"
                })
            }
            Some(Mark::SoftHyphen) if c.width > 0 => stream.push_str("-"),
            _ => stream.push_str(&c.grapheme),
        }
        ends.push(stream.len());
    }
    let mut rows = Vec::new();
    let mut cells = cells.into_iter();
    let mut start = 0;
    let mut index = 0;
    while start < stream.len() {
        let br = wrap_rules::next_row(&stream[start..], width.into(), policy, !rows.is_empty());
        let mut row = VisualRow {
            indent: br.indent as u16,
            width: br.indent as u16,
            ..Default::default()
        };
        let end = start + br.end;
        while start < end {
            let mut cell = cells.next().unwrap();
            start = ends[index];
            index += 1;
            if start == end && (br.hyphen || (start < stream.len() && cell.grapheme == "\u{ad}")) {
                cell.grapheme = "-".into();
                cell.width = 1;
            }
            row.width = row.width.saturating_add(cell.width);
            row.cells.push(cell);
        }
        rows.push(row);
    }
    rows
}

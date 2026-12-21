#![deny(unsafe_code)]
//! Shared projected cell boundaries for painting and vertical motion.
use super::{
    MarkdownEditor,
    body::{self, Row},
};
use crate::commands::tree::tui::theme::{PaletteName, Theme, Tier};
use ratatui_core::{
    style::Style,
    text::{Line, Span},
};

// Keep offsets in the original projection. A soft break only changes the
// start of a row, never the styles or source coordinates of the moved word.
/// Break the undecorated text; a painted space or soft hyphen must not change its break class.
pub(super) fn page_break(text: &str, width: usize, continuation: bool) -> (usize, bool) {
    use super::super::editor_chrome::{contribution::WrapPolicy, wrap_rules};
    let next = wrap_rules::next_row(text, width, WrapPolicy::Prose, continuation);
    (next.end, next.hyphen)
}

type LogicalRows = std::iter::Peekable<std::vec::IntoIter<super::page_lines::Logical>>;
/// Merge by source anchor before the shared wrap pass, including skipped blank hosts.
pub(super) fn next_logical(
    lines: &mut LogicalRows,
    blocks: &mut LogicalRows,
) -> Option<super::page_lines::Logical> {
    if blocks
        .peek()
        .is_some_and(|b| b.review_before || lines.peek().is_none_or(|l| l.source > b.source))
    {
        blocks.next()
    } else {
        lines.next()
    }
}

fn starts(spans: &[Span<'_>], width: usize, word_wrap: bool, caret_at_end: bool) -> Vec<usize> {
    let mut rows = vec![0];
    let (mut start, mut total, mut space) = (0, 0, 0);
    for span in spans {
        for g in span.styled_graphemes(Style::default()) {
            let size = Span::raw(g.symbol).width();
            let whitespace = word_wrap && g.symbol.chars().all(char::is_whitespace);
            if total > start && total + size - start > width {
                start = if !whitespace && space > start && total + size - space <= width {
                    space
                } else {
                    total
                };
                rows.push(start);
            }
            total += size;
            if whitespace {
                space = total;
            }
        }
    }
    if caret_at_end && total - start >= width {
        rows.push(total);
    }
    rows
}

#[allow(clippy::too_many_arguments)]
pub(super) fn append(
    rows: &mut Vec<Row>,
    spans: Vec<Span<'static>>,
    map: &[usize],
    word_wrap: bool,
    width: usize,
    source: usize,
    character: Option<usize>,
    cursor: &mut Option<(usize, usize)>,
) {
    let cell = character.and_then(|c| map.get(c)).copied();
    let breaks = starts(
        &spans,
        width,
        word_wrap,
        cell.is_some() && cell == map.last().copied(),
    );
    if let Some(cell) = cell
        && cursor.is_none()
    {
        let y = breaks.partition_point(|&start| start <= cell) - 1;
        *cursor = Some((cell - breaks[y], rows.len() + y));
    }
    let base = rows.len();
    rows.extend(breaks.iter().map(|_| Row {
        line: Line::default(),
        pixels: Vec::new(),
        source,
        first: false,
        columns: Vec::new(),
    }));
    let (mut y, mut total, mut col) = (0, 0, 0);
    for span in &spans {
        for g in span.styled_graphemes(Style::default()) {
            if breaks.get(y + 1) == Some(&total) {
                y += 1;
            }
            while map.get(col + 1).is_some_and(|&cell| cell <= total) {
                if map[col] == total {
                    break;
                }
                col += 1;
            }
            let row = &mut rows[base + y];
            let size = Span::raw(g.symbol).width();
            row.columns.extend(std::iter::repeat_n(col, size));
            row.line
                .spans
                .push(Span::styled(g.symbol.to_owned(), g.style));
            total += size;
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct PaneWidth {
    pub cells: u16,
    pub tier: Option<Tier>,
    pub split_source: bool,
}

struct Layout {
    breaks: Vec<usize>,
    map: Vec<usize>,
    inset: usize,
}

impl Layout {
    fn new(editor: &MarkdownEditor, number: usize, theme: &Theme) -> Self {
        let (spans, map, wrap, inset) = body::editable_line(editor, number, theme);
        let width = match editor.viewport_width.cells {
            0 => usize::MAX, // No viewport yet.
            w => usize::from(w) - inset * 2,
        };
        let caret_at_end = number == editor.cursor_row && editor.cursor_col + 1 == map.len();
        Self {
            breaks: starts(&spans, width, wrap, caret_at_end),
            map,
            inset,
        }
    }

    fn nearest(&self, y: usize, goal: usize) -> usize {
        let start = self.breaks[y];
        let end = self.breaks.get(y + 1).copied().unwrap_or(usize::MAX);
        let first = self.map.partition_point(|&cell| cell < start);
        let last = self.map.partition_point(|&cell| cell < end);
        (first..last)
            .min_by_key(|&col| (self.map[col] - start + self.inset).abs_diff(goal))
            .unwrap_or(first.min(self.map.len() - 1))
    }
}

impl MarkdownEditor {
    pub(super) fn vertical(&mut self, down: bool, mut steps: usize) {
        // Only tier affects the widths of projected Markdown symbols.
        if self.is_page_mode() {
            self.page_vertical(down, steps);
            return;
        }
        let theme = Theme::new(
            PaletteName::MisanthropicDark,
            self.viewport_width.tier.unwrap_or(Tier::T3),
        );
        let mut number = self.cursor_row;
        let mut line = Layout::new(self, number, &theme);
        let cell = line.map[self.cursor_col];
        let mut y = line.breaks.partition_point(|&start| start <= cell) - 1;
        let origin = (number, y);
        let goal = *self
            .desired_visual_x
            .get_or_insert(cell - line.breaks[y] + line.inset);
        // Each crossing consumes at least one step. Never project lines beyond the destination.
        loop {
            let available = if down { line.breaks.len() - 1 - y } else { y };
            let advance = steps.min(available);
            y = if down { y + advance } else { y - advance };
            steps -= advance;
            if steps == 0
                || (if down {
                    number + 1 == self.line_count()
                } else {
                    number == 0
                })
            {
                break;
            }
            number = if down { number + 1 } else { number - 1 };
            line = Layout::new(self, number, &theme);
            y = if down { 0 } else { line.breaks.len() - 1 };
            steps -= 1;
        }
        if (number, y) != origin {
            self.cursor_row = number;
            self.cursor_col = line.nearest(y, goal);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::UiLang;
    use super::*;
    use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    #[test]
    fn narrow_wrap_moves_styled_wide_word_and_caret_together() {
        let spans = vec![
            Span::raw("abc "),
            Span::styled(
                "界xy",
                Style::new().add_modifier(ratatui_core::style::Modifier::BOLD),
            ),
        ];
        let mut rows = Vec::new();
        let mut cursor = None;
        append(
            &mut rows,
            spans,
            &[0, 1, 2, 3, 4, 6, 7, 8],
            true,
            6,
            0,
            Some(5),
            &mut cursor,
        );
        assert_eq!(cursor, Some((2, 1)));
        assert_eq!(rows[1].columns, [4, 4, 5, 6]);
        assert_eq!(
            rows[1].line.spans[0].style,
            Style::new().add_modifier(ratatui_core::style::Modifier::BOLD)
        );
    }

    #[test]
    fn shift_page_retains_anchor_and_goal_across_short_row() {
        let mut editor = MarkdownEditor::new("abcd\nx\nabcdefghij", "Draft", UiLang::En);
        editor.set_viewport(5, 1);
        editor.cursor_col = 3;
        for expected in [(1, 1), (2, 3), (2, 8)] {
            editor.handle_key(KeyEvent::new(KeyCode::PageDown, KeyModifiers::SHIFT));
            assert_eq!(editor.selection_anchor, Some((0, 3)));
            assert_eq!((editor.cursor_row, editor.cursor_col), expected);
        }
    }
}

#[cfg(test)]
#[path = "w2_md_caveats_a_tests.rs"]
mod w2_md_caveats_a_tests;

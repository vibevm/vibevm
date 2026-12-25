#![deny(unsafe_code)]
use super::super::editor_chrome::{row::PageRow, scroll, sheet::SheetPlan};
use super::{MarkdownEditor, PreviewMode, page_lines::Logical, visual_layout};
use crate::commands::tree::tui::theme::{PaletteName, Theme, Tier};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Modifier, Style},
};
use unicode_width::UnicodeWidthStr;

#[path = "page_scroll.rs"]
mod table;
pub(super) use table::TableScroll;
struct Ink {
    x: usize,
    text: String,
    style: Style,
}
#[derive(Default)]
struct Row {
    source: usize,
    last: usize,
    first: bool,
    virtual_gap: bool,
    code: bool,
    inset: usize,
    edge: Option<bool>,
    grid: bool,
    ink: Vec<Ink>,
    virtual_cells: Vec<std::ops::Range<usize>>,
    cols: Vec<usize>,
    end: usize,
}
impl Row {
    fn add(&mut self, text: &str, style: Style, col: usize, size: usize) {
        let x = self.cols.len();
        self.cols.extend(std::iter::repeat_n(col, size));
        if !text.is_empty() && text != "\t" {
            self.ink.push(Ink {
                x,
                text: text.to_owned(),
                style,
            });
        }
    }
    fn column(&self, x: usize) -> usize {
        self.cols.get(x).copied().unwrap_or(self.end)
    }
}
fn append(rows: &mut Vec<Row>, line: Logical, width: usize, wrap: bool, t: &Theme) {
    let (mut offset, mut i) = (0, 0);
    let mut first_real = true;
    loop {
        let mut row = Row {
            source: line.source,
            last: line.last,
            first: first_real,
            virtual_gap: line.virtual_gap,
            code: line.code,
            edge: line.edge,
            grid: line.grid,
            end: line.end,
            ..Default::default()
        };
        if i == 0 && line.inset > 0 {
            row.cols.resize(line.inset.min(width.saturating_sub(1)), 0);
        }
        if i > 0 {
            row.add(
                &line.prefix,
                t.chrome_subtext_on(t.page()),
                line.units[i].col,
                line.prefix.width(),
            );
        }
        row.inset = row.cols.len();
        let available = width.saturating_sub(row.cols.len()).max(1);
        let rest = &line.breaks[offset..];
        let (bytes, hyphen) = if wrap && line.code {
            use super::super::editor_chrome::{contribution::WrapPolicy, wrap_rules};
            let next = wrap_rules::next_row(
                rest,
                width,
                WrapPolicy::Code {
                    continuation_indent: row.inset as u16,
                },
                i > 0,
            );
            (next.end, false)
        } else if wrap {
            visual_layout::page_break(rest, available, i > 0)
        } else {
            (rest.len(), false)
        };
        let stop = offset + bytes;
        let start = i;
        while let Some(u) = line.units.get(i) {
            if i > start && u.end > stop {
                break;
            }
            let raw = &line.breaks[offset..u.end];
            let text = if hyphen && u.end == stop {
                "-"
            } else {
                &u.text
            };
            let size = if raw == "\t" {
                4 - row.cols.len() % 4
            } else {
                text.width()
            };
            if wrap && row.cols.len() + size > width && i > start && (line.code || raw != " ") {
                break;
            }
            if u.virtual_ink {
                row.virtual_cells
                    .push(row.cols.len()..row.cols.len() + size);
            }
            row.add(text, u.style, u.col, size);
            offset = u.end;
            i += 1;
        }
        if let Some(next) = line.units.get(i) {
            row.end = next.col;
        }
        if i > start
            && line.units[start..i].iter().all(|u| u.virtual_ink)
            && (i < line.units.len() || !first_real)
        {
            row.virtual_gap = true;
        }
        if !row.virtual_gap {
            first_real = false;
        }
        rows.push(row);
        if i == line.units.len() {
            break;
        }
    }
}
fn caret(rows: &[Row], source: usize, col: usize) -> Option<(usize, usize)> {
    let y = rows
        .iter()
        .rposition(|r| {
            !r.virtual_gap && r.source == source && r.cols.first().is_none_or(|&first| first <= col)
        })
        .or_else(|| {
            rows.iter()
                .position(|r| !r.virtual_gap && r.source == source)
        })?;
    let row = &rows[y];
    let mut x = row.cols.partition_point(|&c| c < col).max(row.inset);
    for r in &row.virtual_cells {
        if r.contains(&x) && row.column(x) == col {
            x = r.end;
        }
    }
    Some((x, y))
}
impl MarkdownEditor {
    fn page_rows(
        &self,
        mode: PreviewMode,
        width: usize,
        t: &Theme,
        range: std::ops::Range<usize>,
        navigating: bool,
    ) -> Vec<Row> {
        let mut rows = Vec::new();

        let mut lines = self.page_lines(mode, width, t, range.clone());
        let mut blocks = self
            .page
            .review
            .blocks(range, mode, t)
            .into_iter()
            .peekable();
        if self.page.review.active {
            for line in &mut lines {
                if line.grid && !line.virtual_gap {
                    self.page
                        .review
                        .decorate(line, line.source, 0, mode == PreviewMode::Source, t);
                }
            }
        }
        let mut lines = lines.into_iter().peekable();
        while let Some(mut line) = visual_layout::next_logical(&mut lines, &mut blocks) {
            let wrap = !line.grid
                && (self.page.prefs.soft_wrap || (mode == PreviewMode::Reading && !line.code));
            // Vertical movement must still be able to reveal an opening fence.
            let label = if navigating { None } else { line.label.take() };
            let first = rows.len();
            let pad = if line.code && mode != PreviewMode::Source {
                super::injections::code_inset(t.tier()).min(width.saturating_sub(1) / 2)
            } else {
                0
            };
            append(&mut rows, line, width - 2 * pad, wrap, t);
            for row in &mut rows[first..] {
                row.inset += pad;
                for r in &mut row.virtual_cells {
                    r.start += pad;
                    r.end += pad;
                }
                let origin = row.cols.first().copied().unwrap_or(0);
                for _ in 0..pad {
                    row.cols.insert(0, origin);
                }
                for run in &mut row.ink {
                    run.x += pad;
                }
            }
            if let Some(tag) = label.filter(|s| !s.is_empty() && s.width() + 2 * pad <= width) {
                rows[first].ink.push(Ink {
                    x: width - pad - tag.width(),
                    text: tag,
                    style: t.page_mark(),
                });
            }
        }
        rows
    }
    pub(super) fn page_vertical(&mut self, down: bool, steps: usize) {
        let t = Theme::new(
            PaletteName::MisanthropicDark,
            self.viewport_width.tier.unwrap_or(Tier::T3),
        );
        let mode = if self.mode == PreviewMode::Split {
            PreviewMode::Source
        } else {
            self.mode
        };
        let width = usize::from(self.viewport_width.cells.max(1));
        // Request a fixed number of logical neighbours, even across a
        // collapsed run containing thousands of blank source lines.
        let radius = steps + 3;
        let mut range = self.cursor_row.saturating_sub(radius)
            ..(self.cursor_row + radius + 1).min(self.line_count());
        if mode == PreviewMode::Live {
            let runs = &self.document_outline().blanks;
            let i = runs.partition_point(|r| r.end <= self.cursor_row);
            for run in runs[i..].iter().take(radius) {
                if run.start >= range.end {
                    break;
                }
                range.end =
                    (range.end + run.end - run.start.max(self.cursor_row)).min(self.line_count());
            }
            let j = runs.partition_point(|r| r.start <= self.cursor_row);
            for run in runs[..j].iter().rev().take(radius) {
                if run.end <= range.start {
                    break;
                }
                range.start = range
                    .start
                    .saturating_sub(run.end.min(self.cursor_row) - run.start);
            }
        }
        let rows = self.page_rows(mode, width, &t, range, true);
        let Some((x, y)) = caret(&rows, self.cursor_row, self.cursor_col) else {
            return;
        };
        let goal = *self.desired_visual_x.get_or_insert(x);
        let mut dest = if down {
            (y + steps).min(rows.len() - 1)
        } else {
            y.saturating_sub(steps)
        };
        while rows[dest].virtual_gap
            && (if down {
                dest + 1 < rows.len()
            } else {
                dest > 0
            })
        {
            if down {
                dest += 1;
            } else {
                dest -= 1;
            }
        }
        if dest != y && !rows[dest].virtual_gap {
            let row = &rows[dest];
            self.cursor_row = row.source;
            self.cursor_col = row.column(goal);
            self.clamp_cursor();
        }
    }
    pub(super) fn page_pane(
        &mut self,
        plan: SheetPlan,
        mode: PreviewMode,
        buf: &mut Buffer,
        t: &Theme,
        right: Option<u16>,
    ) {
        let area = plan.text;
        buf.set_style(plan.page, t.page());
        if area.is_empty() {
            return;
        }
        let source = mode == PreviewMode::Source;
        let reading = mode == PreviewMode::Reading;
        let w = usize::from(area.width);
        let h = usize::from(area.height);
        if !reading || self.mode != PreviewMode::Split {
            self.set_viewport(area.width, area.height);
            self.viewport_width.tier = Some(t.tier());
            self.viewport_width.split_source = self.mode == PreviewMode::Split;
        }
        let follow = reading && (self.mode == PreviewMode::Split || self.search.open);
        let scroll = if reading {
            self.preview_scroll
        } else {
            self.scroll_row
        };
        let total = self.line_count();
        let bounded = total > h * 4 + 128;
        let anchor = if follow || !reading && !self.mouse_scrolled {
            self.cursor_row
        } else {
            scroll.min(total - 1)
        };
        let range = if bounded {
            anchor.saturating_sub(h)..(anchor + h + 8).min(total)
        } else {
            0..total
        };
        self.last_layout_lines += range.len();
        let rows = self.page_rows(mode, w, t, range, false);
        if rows.is_empty() {
            return;
        }
        let cursor = if reading {
            None
        } else {
            caret(&rows, self.cursor_row, self.cursor_col)
        };
        let p = self.page.prefs;
        let off = usize::from(p.scroll_off);
        let band = scroll::band(off, h);
        let pane = usize::from(reading);
        let mut start = if bounded {
            let base = rows.partition_point(|r| r.last < scroll);
            let sub = self.page.anchors[pane]
                .filter(|(line, _)| *line == scroll)
                .map_or(0, |(_, n)| n);
            base.saturating_add(sub)
        } else {
            scroll
        };
        start = start.min(rows.len().saturating_sub(h - band));
        if follow {
            start = rows
                .partition_point(|r| r.last < self.cursor_row)
                .saturating_sub(h / 2)
                .min(rows.len().saturating_sub(h));
        }
        if let Some((x, y)) = cursor {
            start = self.page.scroll.follow(start, y, h, rows.len(), off);
            if !self.page.scroll.suppress_scroll_until_key {
                self.page.left = if p.soft_wrap && !rows[y].grid {
                    0
                } else {
                    scroll::follow_x(self.page.left, x, w, usize::from(p.scroll_off_h))
                };
            }
        }
        let saved = if bounded { rows[start].source } else { start };
        if !follow {
            self.page.anchors[pane] = bounded.then(|| {
                (
                    saved,
                    start.saturating_sub(rows.partition_point(|r| r.last < saved)),
                )
            });
        }
        if !reading {
            self.scroll_row = saved;
        } else if !follow {
            self.preview_scroll = saved;
        }
        if reading && self.mode != PreviewMode::Split {
            self.table_scroll.update(&rows, start, h, w);
            let max_left = rows
                .iter()
                .filter(|r| r.code)
                .map(|r| r.cols.len().saturating_sub(w))
                .max()
                .unwrap_or(0);
            self.page.left = self.page.left.min(max_left);
        }
        let g = self.page_glyphs(t);
        let decorations = super::super::editor_chrome::row::Decorations::new(
            self,
            self.cursor_row,
            self.zen,
            p.special,
            g,
        );
        let selection = self.selection();
        for (dy, r) in rows.iter().skip(start).take(h).enumerate() {
            let y = area.y + dy as u16;
            let left = if reading && r.grid {
                self.table_scroll.offset(start + dy)
            } else if !r.grid
                && (reading && (!r.code || self.mode == PreviewMode::Split)
                    || p.soft_wrap && !reading)
            {
                0
            } else {
                self.page.left
            };
            if r.code && matches!(t.tier(), Tier::T2 | Tier::T3) {
                buf.set_style(Rect::new(area.x, y, area.width, 1), t.code());
            } else if r.code && !source && w > 2 {
                let ascii = g.ascii();
                let (l, right) = match (ascii, r.edge) {
                    (true, Some(_)) => ("+", "+"),
                    (true, None) => ("|", "|"),
                    (_, Some(true)) => ("╭", "╮"),
                    (_, Some(false)) => ("╰", "╯"),
                    _ => ("│", "│"),
                };
                if r.edge.is_some() {
                    buf.set_stringn(
                        area.x + 1,
                        y,
                        if ascii { "-" } else { "─" }.repeat(w - 2),
                        w - 2,
                        t.dim(),
                    );
                }
                buf.set_stringn(area.x, y, l, 1, t.dim());
                buf.set_stringn(area.right() - 1, y, right, 1, t.dim());
            }
            for run in &r.ink {
                if run.x >= left && run.x + run.text.width() <= left + w {
                    buf.set_stringn(
                        area.x + (run.x - left) as u16,
                        y,
                        &run.text,
                        w - (run.x - left),
                        run.style,
                    );
                }
            }
            if r.virtual_gap && !r.virtual_cells.is_empty() {
                continue;
            }
            {
                for dx in 0..w {
                    let col = r.column(dx + left);
                    let x = area.x + dx as u16;
                    self.mouse_cells
                        .push((Rect::new(x, y, 1, 1), r.source, col));
                    if !r.virtual_gap
                        && dx + left < r.cols.len()
                        && selection
                            .as_ref()
                            .is_some_and(|s| s.contains(&(r.source, col)))
                    {
                        buf[(x, y)].set_style(if matches!(t.tier(), Tier::T0 | Tier::T1) {
                            Style::new().add_modifier(Modifier::REVERSED)
                        } else {
                            t.cursor_active()
                        });
                    }
                }
            }
            if reading {
                self.preview_button(r.source, Rect::new(area.x, y, w as u16, 1), buf, t);
            }
            let overflow = r.grid || !p.soft_wrap && (!reading || r.code);
            if self.page.chrome.blame > 0 && r.first && !r.virtual_gap {
                self.page.chrome.rows.push((y, r.source));
            }
            PageRow {
                number: (source && r.first).then_some(r.source + 1),
                line: r.source,
                continued: !r.first,
                code: source || r.code,
                grid: r.grid,
                left: overflow && left > 0,
                right: overflow && r.cols.len() > left + w,
            }
            .paint(
                plan,
                y,
                &decorations,
                buf,
                t,
                self.page_contribution().changes(),
            );
        }
        if let Some(right) = right
            && right > area.right()
            && (rows.len() > h || bounded)
        {
            let x = right - 1;
            let (count, pos) = if bounded {
                (total, saved)
            } else {
                (rows.len(), start)
            };
            let size = (h * h / count).max(1);
            let offset = (h - size) * pos.min(count - h) / (count - h);
            let glyph = g.scrollbar();
            let style = t.page_mark();
            for i in offset..offset + size {
                buf.set_stringn(x, area.y + i as u16, glyph, 1, style);
            }
        }
        if let Some((x, y)) = cursor
            && y >= start
            && y < start + h
            && x >= self.page.left
        {
            let x = (x - self.page.left).min(w - 1);
            buf[(area.x + x as u16, area.y + (y - start) as u16)]
                .set_style(Style::new().add_modifier(Modifier::REVERSED | Modifier::UNDERLINED));
        }
    }
}

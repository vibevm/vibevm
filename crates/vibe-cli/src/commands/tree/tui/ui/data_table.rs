//! Render-only editorial tables. Geometry is produced by the same layout that paints cells.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-037#components");
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::Style,
    text::{Line, Span},
};

use super::super::theme::Theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Width {
    Fixed(u16),
    Min(u16),
    Fill(u16),
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Left,
    Right,
}
#[derive(Debug, Clone)]
pub struct Column<'a> {
    pub title: Line<'a>,
    pub width: Width,
    pub align: Align,
    pub min_table_width: u16,
    pub sortable: bool,
    /// None means unsorted; true means ascending.
    pub sort: Option<bool>,
}
impl<'a> Column<'a> {
    pub fn new(title: impl Into<Line<'a>>, width: Width) -> Self {
        Self {
            title: title.into(),
            width,
            align: Align::Left,
            min_table_width: 0,
            sortable: false,
            sort: None,
        }
    }
    pub fn right(mut self) -> Self {
        self.align = Align::Right;
        self
    }
    pub fn visible_at(mut self, width: u16) -> Self {
        self.min_table_width = width;
        self
    }
    pub fn sortable(mut self, sort: Option<bool>) -> Self {
        self.sortable = true;
        self.sort = sort;
        self
    }
}

/// Logical indices, never viewport-relative. Invisible columns/rows have no hit rectangle.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct TableGeometry {
    pub rows: Vec<(Rect, usize)>,
    pub headers: Vec<(Rect, usize)>,
    pub body: Rect,
    pub offset: usize,
}

pub struct DataTable<'a> {
    pub columns: Vec<Column<'a>>,
    pub rows: Vec<Vec<Line<'a>>>,
    pub selected: Option<usize>,
    pub offset: Option<usize>,
    pub header: bool,
}
impl<'a> DataTable<'a> {
    pub fn new(columns: Vec<Column<'a>>, rows: Vec<Vec<Line<'a>>>) -> Self {
        Self {
            columns,
            rows,
            selected: None,
            offset: None,
            header: true,
        }
    }
    pub fn selected(mut self, selected: usize) -> Self {
        self.selected = Some(selected);
        self
    }
    pub fn offset(mut self, offset: usize) -> Self {
        self.offset = Some(offset);
        self
    }
    pub fn without_header(mut self) -> Self {
        self.header = false;
        self
    }

    pub fn render(&self, area: Rect, buf: &mut Buffer, theme: &Theme) -> TableGeometry {
        let area = area.intersection(buf.area);
        let mut geometry = TableGeometry::default();
        if area.is_empty() {
            return geometry;
        }
        fill(area, buf, theme.panel());
        let header_height = if self.header { 2.min(area.height) } else { 0 };
        let height = area.height.saturating_sub(header_height);
        let scrollbar = self.rows.len() > usize::from(height) && height > 0;
        let width = area.width.saturating_sub(u16::from(scrollbar));
        let cells = self.layout(width, area.width);
        if self.header {
            for &(index, x, width) in &cells {
                let column = &self.columns[index];
                let mut title = column.title.clone();
                if let Some(ascending) = column.sort {
                    title
                        .spans
                        .push(Span::raw(if ascending { " ▲" } else { " ▼" }));
                }
                let rect = Rect::new(area.x + x, area.y, width, 1);
                paint_line(&title, rect, buf, theme.header(), column.align);
                if column.sortable && width > 0 {
                    geometry.headers.push((rect, index));
                }
            }
            if area.height > 1 {
                buf.set_stringn(
                    area.x,
                    area.y + 1,
                    "─".repeat(usize::from(area.width)),
                    usize::from(area.width),
                    theme.border(),
                );
            }
        }
        geometry.body = Rect::new(area.x, area.y + header_height, area.width, height);
        let start = self
            .offset
            .unwrap_or_else(|| {
                self.selected
                    .unwrap_or(0)
                    .saturating_sub(usize::from(height).saturating_sub(1))
            })
            .min(self.rows.len().saturating_sub(1));
        geometry.offset = start;
        for (index, row) in self
            .rows
            .iter()
            .enumerate()
            .skip(start)
            .take(usize::from(height))
        {
            let y = geometry.body.y + (index - start) as u16;
            let rect = Rect::new(area.x, y, area.width, 1);
            let style = theme.panel().patch(if self.selected == Some(index) {
                theme.row_selection()
            } else {
                theme.text()
            });
            fill(rect, buf, style);
            for &(column, x, width) in &cells {
                if let Some(value) = row.get(column) {
                    // Preserve semantic foregrounds; selection owns the entire row background.
                    let mut value = value.clone();
                    if self.selected == Some(index) {
                        value.style.bg = None;
                        for span in &mut value.spans {
                            span.style.bg = None;
                        }
                    }
                    paint_line(
                        &value,
                        Rect::new(area.x + x, y, width, 1),
                        buf,
                        style,
                        self.columns[column].align,
                    );
                }
            }
            geometry.rows.push((rect, index));
        }
        if scrollbar {
            let thumb = (usize::from(height) * usize::from(height) / self.rows.len()).max(1);
            let travel = usize::from(height).saturating_sub(thumb);
            let position = start.min(self.rows.len().saturating_sub(usize::from(height))) * travel
                / self.rows.len().saturating_sub(usize::from(height)).max(1);
            for row in 0..usize::from(height) {
                let symbol = if (position..position + thumb).contains(&row) {
                    "┃"
                } else {
                    "│"
                };
                buf.set_string(
                    area.right() - 1,
                    geometry.body.y + row as u16,
                    symbol,
                    theme.border(),
                );
            }
        }
        geometry
    }

    fn layout(&self, width: u16, table_width: u16) -> Vec<(usize, u16, u16)> {
        let visible: Vec<_> = self
            .columns
            .iter()
            .enumerate()
            .filter(|(_, c)| c.min_table_width <= table_width)
            .collect();
        let gap = if width >= visible.len().saturating_mul(2) as u16 {
            1
        } else {
            0
        };
        let budget = width.saturating_sub(gap * visible.len().saturating_sub(1) as u16);
        let mut widths: Vec<u16> = visible
            .iter()
            .map(|(_, c)| match c.width {
                Width::Fixed(n) | Width::Min(n) => n,
                Width::Fill(_) => 1,
            })
            .collect();
        let mut total: u32 = widths.iter().map(|&n| u32::from(n)).sum();
        // Shrink elastic columns before fixed ones; saturate even at one-cell terminals.
        for fixed in [false, true] {
            while total > u32::from(budget) {
                let candidate = visible
                    .iter()
                    .enumerate()
                    .filter(|(i, (_, c))| {
                        matches!(c.width, Width::Fixed(_)) == fixed && widths[*i] > 1
                    })
                    .max_by_key(|(i, _)| widths[*i])
                    .map(|(i, _)| i);
                let Some(i) = candidate else {
                    break;
                };
                widths[i] -= 1;
                total -= 1;
            }
        }
        while total > u32::from(budget) {
            let Some(i) = widths.iter().rposition(|&n| n > 0) else {
                break;
            };
            widths[i] -= 1;
            total -= 1;
        }
        // Min columns grow to fit their content; Fill columns receive remaining weighted space.
        for (slot, (index, column)) in visible.iter().enumerate() {
            if !matches!(column.width, Width::Min(_)) {
                continue;
            }
            let natural = self
                .rows
                .iter()
                .filter_map(|row| row.get(*index))
                .map(Line::width)
                .chain(std::iter::once(column.title.width()))
                .max()
                .unwrap_or(0)
                .min(u16::MAX as usize) as u16;
            let extra = natural
                .saturating_sub(widths[slot])
                .min(budget.saturating_sub(total as u16));
            widths[slot] += extra;
            total += u32::from(extra);
        }
        let extra = budget.saturating_sub(total as u16);
        let weight: u32 = visible
            .iter()
            .map(|(_, c)| match c.width {
                Width::Fill(n) => u32::from(n.max(1)),
                _ => 0,
            })
            .sum();
        let mut assigned = 0;
        for (slot, (_, c)) in visible.iter().enumerate() {
            if let Width::Fill(n) = c.width {
                let share = (u32::from(extra) * u32::from(n.max(1)) / weight.max(1)) as u16;
                widths[slot] += share;
                assigned += share;
            }
        }
        if let Some(slot) = visible
            .iter()
            .rposition(|(_, c)| matches!(c.width, Width::Fill(_)))
        {
            widths[slot] += extra.saturating_sub(assigned);
        }
        let mut x = 0u16;
        visible
            .iter()
            .zip(widths)
            .map(|((index, _), n)| {
                let n = n.min(width.saturating_sub(x));
                let result = (*index, x.min(width), n);
                x = x.saturating_add(n).saturating_add(gap);
                result
            })
            .collect()
    }
}

fn fill(area: Rect, buf: &mut Buffer, style: Style) {
    for y in area.y..area.bottom() {
        for x in area.x..area.right() {
            buf[(x, y)].reset();
            buf[(x, y)].set_style(style);
        }
    }
}

/// Clip by grapheme display cells, never bytes or scalar count. Styles survive truncation.
fn paint_line(line: &Line<'_>, area: Rect, buf: &mut Buffer, base: Style, align: Align) {
    if area.width == 0 {
        return;
    }
    let truncated = line.width() > usize::from(area.width);
    let budget = usize::from(area.width).saturating_sub(usize::from(truncated));
    let mut spans = Vec::new();
    let mut used = 0;
    for grapheme in line.styled_graphemes(base) {
        let width = Span::raw(grapheme.symbol).width();
        if used + width > budget {
            break;
        }
        spans.push(Span::styled(grapheme.symbol, grapheme.style));
        used += width;
    }
    if truncated {
        spans.push(Span::styled("…", base.patch(line.style)));
        used += 1;
    }
    let x = area.x
        + if align == Align::Right {
            area.width.saturating_sub(used as u16)
        } else {
            0
        };
    buf.set_line(
        x,
        area.y,
        &Line::from(spans),
        area.right().saturating_sub(x),
    );
    // Buffer::set_stringn resets continuation cells of wide graphemes. Restore
    // their row ground without overwriting semantic foregrounds on lead cells.
    if let Some(bg) = base.bg {
        buf.set_style(area, Style::default().bg(bg));
    }
}

#[cfg(test)]
#[path = "data_table_tests.rs"]
mod tests;

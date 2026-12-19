#![deny(unsafe_code)]
pub(crate) use super::super::data_table::Align as TableAlign;
use super::*;
pub(crate) const COL_GAP: u16 = 2;
pub(crate) enum TruncateMode {
    Tail,
    Head,
}
pub(crate) struct TableCol {
    pub id: &'static str,
    pub title: String,
    pub min: u16,
    pub weight: u16,
    pub align: TableAlign,
    pub truncate: TruncateMode,
    /// Drop lower ranks first; `None` stays. For all-or-nothing columns
    /// set `min` to the desired display width and `weight` to zero.
    pub drop_rank: Option<u8>,
}
#[derive(Debug)]
pub(crate) struct ColumnSpan {
    pub index: usize,
    pub x: u16,
    pub width: u16,
}
pub(crate) struct TableGeometry {
    pub columns: Vec<ColumnSpan>,
}
impl TableGeometry {
    pub fn plan(width: u16, cols: &[TableCol]) -> Self {
        let mut indices: Vec<_> = (0..cols.len()).collect();
        while indices
            .iter()
            .map(|&i| usize::from(cols[i].min.max(1)))
            .sum::<usize>()
            + 2 * indices.len().saturating_sub(1)
            > usize::from(width)
        {
            let Some((_, slot)) = indices
                .iter()
                .enumerate()
                .filter_map(|(slot, &i)| Some((cols[i].drop_rank?, slot)))
                .min()
            else {
                break;
            };
            indices.remove(slot);
        }
        indices.truncate((usize::from(width) + 2) / 3);
        let budget = width - COL_GAP * cells(indices.len().saturating_sub(1));
        let specs: Vec<_> = indices
            .iter()
            .map(|&i| (cols[i].min.max(1), cols[i].weight))
            .collect();
        let mut x = 0u16;
        let columns = indices
            .into_iter()
            .zip(panel::widths(budget, &specs))
            .filter(|&(_, w)| w > 0)
            .map(|(index, width)| {
                let col = ColumnSpan { index, x, width };
                x = x.saturating_add(width).saturating_add(COL_GAP);
                col
            })
            .collect();
        Self { columns }
    }
}
pub(crate) fn paint_table_header(
    row: Rect,
    geom: &TableGeometry,
    cols: &[TableCol],
    theme: &Theme,
    buf: &mut Buffer,
) {
    paint(row, geom, cols, None, theme, buf)
}
pub(crate) fn paint_table_row(
    row: Rect,
    geom: &TableGeometry,
    cols: &[TableCol],
    values: &[&str],
    theme: &Theme,
    buf: &mut Buffer,
) {
    paint(row, geom, cols, Some(values), theme, buf)
}
fn paint(
    row: Rect,
    geom: &TableGeometry,
    cols: &[TableCol],
    values: Option<&[&str]>,
    theme: &Theme,
    buf: &mut Buffer,
) {
    let mut row = row.intersection(buf.area);
    if row.is_empty() {
        return;
    }
    row.height = 1;
    let s = SystemStyle(theme);
    let ink = if values.is_none() {
        s.column_header()
    } else {
        Style::new()
    };
    // Preserve any cursor fill and contrasting ink across both cells and gaps.
    for p in row.positions() {
        buf[p].set_symbol(" ").set_style(ink);
    }
    for span in &geom.columns {
        let i = span.index;
        let col = &cols[i];
        let width = span.width.min(row.width.saturating_sub(span.x));
        if width == 0 {
            continue;
        }
        let text = match values {
            Some(v) => v.get(i).copied().unwrap_or(""),
            None => &col.title,
        };
        let clip = match col.truncate {
            TruncateMode::Tail => wrap::truncate_tail,
            TruncateMode::Head => wrap::truncate_head,
        };
        let text = clip(text, width.into(), s.tier());
        let offset = if col.align == TableAlign::Right {
            width - cells(text.width())
        } else {
            0
        };
        buf.set_string(row.x + span.x + offset, row.y, text, ink);
    }
}

#![deny(unsafe_code)]
use super::{MarkdownEditor, PreviewMode, editing::byte_at};
use std::ops::Range;
use unicode_width::UnicodeWidthStr;

pub(super) fn pipes(line: &str) -> Vec<usize> {
    let mut escaped = false;
    let mut result = Vec::new();
    for (i, c) in line.char_indices() {
        if c == '|' && !escaped {
            result.push(i);
        }
        escaped = c == '\\' && !escaped;
    }
    result
}
fn cells(line: &str) -> Vec<String> {
    let line = line.trim();
    let mut result = Vec::new();
    let mut start = 0;
    for end in pipes(line) {
        if end != 0 {
            result.push(line[start..end].trim().to_owned());
        }
        start = end + 1;
    }
    if start < line.len() {
        result.push(line[start..].trim().to_owned());
    }
    result
}
fn separator(row: &[String]) -> bool {
    !row.is_empty()
        && row.iter().all(|s| {
            let s = s.trim_matches(':');
            !s.is_empty() && s.bytes().all(|c| c == b'-')
        })
}
pub(super) fn table_header(header: &str, divider: &str) -> bool {
    let divider = cells(divider);
    separator(&divider) && cells(header).len() == divider.len()
}
struct Table {
    rows: Range<usize>,
    data: Vec<Vec<String>>,
    row: usize,
    col: usize,
}
impl Table {
    fn render(&self, width: Option<(usize, usize)>) -> String {
        let widths: Vec<_> = (0..self.data[0].len())
            .map(|i| {
                let min = width.filter(|w| w.0 == i).map_or(0, |w| w.1);
                self.data
                    .iter()
                    .map(|r| r[i].width())
                    .max()
                    .unwrap_or_default()
                    .max(min)
            })
            .collect();
        self.data
            .iter()
            .map(|r| {
                let mut line = "|".to_owned();
                for (cell, &w) in r.iter().zip(&widths) {
                    line.push(' ');
                    line.push_str(cell);
                    line.push_str(&" ".repeat(w - cell.width() + 1));
                    line.push('|');
                }
                line
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}
impl MarkdownEditor {
    fn table(&self) -> Option<Table> {
        let here = self.cursor_row;
        let valid = |i| self.fences.block(i).is_none() && !pipes(&self.line_text(i)).is_empty();
        if !valid(here) {
            return None;
        }
        let mut start = here;
        while start > 0 && valid(start - 1) {
            start -= 1;
        }
        let mut end = here + 1;
        while end < self.line_count() && valid(end) {
            end += 1;
        }
        let mut data: Vec<_> = (start..end).map(|i| cells(&self.line_text(i))).collect();
        if data.len() < 2 || !separator(&data[1]) || data[0].len() != data[1].len() {
            return None;
        }
        let cols = data.iter().map(Vec::len).max()?;
        for (i, row) in data.iter_mut().enumerate() {
            row.resize(cols, if i == 1 { "---".into() } else { String::new() });
        }
        let line = self.line_text(here);
        let byte = byte_at(&line, self.cursor_col);
        let col = pipes(&line)
            .iter()
            .filter(|&&b| b < byte)
            .count()
            .saturating_sub(usize::from(line.trim_start().starts_with('|')))
            .min(cols - 1);
        Some(Table {
            rows: start..end,
            data,
            row: here - start,
            col,
        })
    }
    pub(super) fn in_table(&self) -> bool {
        let ranges = &self.document_outline().tables;
        let i = ranges.partition_point(|r| r.end <= self.cursor_row);
        ranges.get(i).is_some_and(|r| r.contains(&self.cursor_row))
    }
    pub(crate) fn insert_table(&mut self, rows: usize, cols: usize) -> bool {
        if self.mode == PreviewMode::Reading
            || rows == 0
            || cols == 0
            || rows.saturating_mul(cols) > 10000
        {
            return false;
        }
        let mut data = vec![vec![String::new(); cols]; rows];
        data.insert(1, vec!["---".into(); cols]);
        let table = Table {
            rows: 0..rows + 1,
            data,
            row: 0,
            col: 0,
        };
        self.insert_block(&table.render(None), 2);
        true
    }
    pub(crate) fn apply_ruler_table_col_width(&mut self, col_idx: usize, new_width: usize) -> bool {
        self.mode != PreviewMode::Reading
            && self.table_action("table.format", Some((col_idx, new_width.min(512))))
    }
    pub(super) fn table_action(&mut self, id: &str, width: Option<(usize, usize)>) -> bool {
        let Some(mut t) = self.table() else {
            return false;
        };
        let cols = t.data[0].len();
        if width.is_some_and(|(i, _)| i >= cols) {
            return false;
        }
        if id == "table.delete"
            || (id == "table.delete.col" && cols == 1)
            || (id == "table.delete.row" && t.data.len() == 2 && t.row == 0)
        {
            let start = t.rows.start;
            self.replace_rows(t.rows, "", (start, 0));
            return true;
        }
        match id {
            "table.row.above" | "table.row.below" => {
                let mut at = t.row + usize::from(id.ends_with("below"));
                if at == 0 {
                    t.data.swap(0, 1);
                } else {
                    at = at.max(2);
                }
                t.data.insert(at, vec![String::new(); cols]);
                t.row = at;
            }
            "table.col.left" | "table.col.right" => {
                t.col += usize::from(id.ends_with("right"));
                for (i, row) in t.data.iter_mut().enumerate() {
                    row.insert(t.col, if i == 1 { "---".into() } else { String::new() });
                }
            }
            "table.delete.col" => {
                for row in &mut t.data {
                    row.remove(t.col);
                }
                t.col = t.col.min(cols - 2);
            }
            "table.delete.row" => {
                if t.row == 1 {
                    return false;
                }
                t.data.remove(t.row);
                if t.row == 0 {
                    t.data.swap(0, 1);
                }
                t.row = t.row.min(t.data.len() - 1);
            }
            "table.align.left" => t.data[1][t.col] = ":---".into(),
            "table.align.right" => t.data[1][t.col] = "---:".into(),
            "table.align.center" => t.data[1][t.col] = ":---:".into(),
            "table.format" => {}
            _ => return false,
        }
        let text = t.render(width);
        let line = text.lines().nth(t.row).unwrap_or_default();
        let col = line[..pipes(line)[t.col]].chars().count() + 2;
        let row = t.rows.start + t.row;
        self.replace_rows(t.rows, &text, (row, col));
        true
    }
}

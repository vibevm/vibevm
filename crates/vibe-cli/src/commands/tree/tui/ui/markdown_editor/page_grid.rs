#![deny(unsafe_code)]
use super::super::table_ops::pipes;
use super::{Kind, Logical, PreviewMode, Projector};
use ratatui_core::style::Modifier;
use std::ops::Range;
use unicode_width::UnicodeWidthStr;

// Keep the character origin of each trimmed cell for hit testing after padding.
fn cells(text: &str) -> Vec<(usize, &str)> {
    let mut result = Vec::new();
    let mut start = 0;
    let mut col = 0;
    for stop in pipes(text).into_iter().chain([text.len()]) {
        let raw = &text[start..stop];
        let value = raw.trim();
        if !value.is_empty() || (start != 0 && stop != text.len()) {
            result.push((
                col + raw.chars().take_while(|c| c.is_whitespace()).count(),
                value,
            ));
        }
        col += raw.chars().count() + 1;
        start = stop + 1;
    }
    result
}

impl Projector<'_> {
    pub(super) fn grid(
        &self,
        out: &mut Vec<Logical>,
        table: &Range<usize>,
        lines: &[(String, Kind, usize)],
    ) {
        let ascii = self.g.mono;
        let bar = if ascii { "|" } else { "│" };
        let marker = self.t.page_mark();
        let mut widths = Vec::new();
        // Measure the bounded layout window, including the row revealed for editing.
        let mut data = Vec::new();
        for (text, _, n) in lines {
            let mut row = Vec::new();
            if *n != table.start + 1 {
                for (i, (base, cell)) in cells(text).into_iter().enumerate() {
                    let mut value = Logical::default();
                    self.append(&mut value, *n, cell, Kind::Cell, Kind::Blank, false);
                    let width: usize = value
                        .units
                        .iter()
                        .map(|u| if u.text == "\t" { 1 } else { u.text.width() })
                        .sum();
                    if widths.len() <= i {
                        widths.push(1);
                    }
                    widths[i] = widths[i].max(width);
                    row.push((base, value, width));
                }
            }
            data.push(row);
        }
        let edge = |source, virtual_gap, chars: [&str; 3], end| {
            let [left, join, right] = if ascii { ["+"; 3] } else { chars };
            let dash = if ascii { "-" } else { "─" };
            let mut line = Logical {
                source,
                last: source,
                virtual_gap,
                grid: true,
                end,
                ..Default::default()
            };
            line.push(left, left, marker, 0);
            let total: usize = widths.iter().map(|w| w + 3).sum();
            let mut x = 0;
            for w in &widths {
                for _ in 0..w + 2 {
                    x += 1;
                    line.push(dash, dash, marker, x * end / total);
                }
                x += 1;
                let c = if x == total { right } else { join };
                line.push(c, c, marker, x * end / total);
            }
            line
        };
        for ((text, _, n), row) in lines.iter().zip(data) {
            let n = *n;
            let end = text.chars().count();
            if n == table.start {
                out.push(edge(n, true, ["┌", "┬", "┐"], 0));
            }
            let mut line = Logical {
                source: n,
                last: n,
                grid: true,
                end,
                ..Default::default()
            };
            if self.mode == PreviewMode::Live && n == self.editor.cursor_row {
                self.append(&mut line, n, text, Kind::Table, Kind::Blank, false);
            } else if n == table.start + 1 {
                line = edge(n, false, ["├", "┼", "┤"], end);
            } else {
                line.push(bar, bar, marker, 0);
                let mut values = row.into_iter();
                for w in &widths {
                    let (base, value, size) = values.next().unwrap_or((end, Logical::default(), 0));
                    line.push(" ", " ", marker, base.saturating_sub(1));
                    for unit in value.units {
                        let style = if n == table.start {
                            unit.style.add_modifier(Modifier::BOLD)
                        } else {
                            unit.style
                        };
                        let glyph = if unit.text == "\t" { " " } else { &unit.text };
                        line.push(glyph, glyph, style, base + unit.col);
                    }
                    let col = base + value.end;
                    for _ in 0..w - size + 1 {
                        line.push(" ", " ", marker, col);
                    }
                    line.push(bar, bar, marker, col);
                }
            }
            out.push(line);
            if n + 1 == table.end {
                out.push(edge(n, true, ["└", "┴", "┘"], end));
            }
        }
    }
}

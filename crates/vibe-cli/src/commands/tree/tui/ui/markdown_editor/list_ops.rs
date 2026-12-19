#![deny(unsafe_code)]
use super::{MarkdownEditor, PreviewMode, editing::marker};
use std::ops::Range;
fn number(s: &str) -> Option<(usize, usize, u64)> {
    let body = s.trim_start_matches(' ');
    let (n, _) = body.split_once(". ")?;
    if !n.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some((s.len() - body.len(), n.len(), n.parse().ok()?))
}
// Keep parent sequences open while processing more deeply indented items.
pub(super) fn renumber(lines: &mut [String]) {
    let mut groups: Vec<Vec<(usize, usize, usize, u64)>> = Vec::new();
    let mut levels: Vec<(usize, usize)> = Vec::new();
    for (row, line) in lines.iter().enumerate() {
        let Some((pad, len, n)) = number(line) else {
            levels.clear();
            continue;
        };
        while levels.last().is_some_and(|&(p, _)| p > pad) {
            levels.pop();
        }
        if levels.last().is_none_or(|&(p, _)| p != pad) {
            levels.push((pad, groups.len()));
            groups.push(Vec::new());
        }
        groups[levels.last().unwrap().1].push((row, pad, len, n));
    }
    for group in groups {
        if group.iter().all(|v| v.3 == 1) {
            continue;
        }
        let first = group[0].3;
        for (i, (row, pad, len, n)) in group.into_iter().enumerate() {
            let value = first.saturating_add(i as u64);
            if value != n {
                lines[row].replace_range(pad..pad + len, &value.to_string());
            }
        }
    }
}
impl MarkdownEditor {
    fn list_span(&self, mut rows: Range<usize>) -> Range<usize> {
        let numbered = |i| self.fences.block(i).is_none() && number(&self.line_text(i)).is_some();
        while rows.start > 0 && numbered(rows.start - 1) {
            rows.start -= 1;
        }
        while rows.end < self.line_count() && numbered(rows.end) {
            rows.end += 1;
        }
        rows
    }
    pub(super) fn numbered_enter(&mut self, row: usize, line: &str, split: usize) -> bool {
        let Some((pad, n, _)) = number(line) else {
            return false;
        };
        let prefix = pad + n + 2;
        if split < prefix || self.fences.block(row).is_some() {
            return false;
        }
        let last = self.doc.char_to_line(self.edit_range().end);
        let span = self.list_span(row..last + 1);
        let mut lines: Vec<_> = (span.start..row).map(|i| self.line_text(i)).collect();
        let end = line[prefix..].trim().is_empty();
        if end {
            lines.push(String::new());
        } else {
            lines.push(line[..split].into());
            lines.push(format!("{}{}", &line[..prefix], &line[split..]));
        }
        lines.extend((last + 1..span.end).map(|i| self.line_text(i)));
        renumber(&mut lines);
        let target = row + usize::from(!end);
        let col = marker(&lines[target - span.start]).map_or(0, |m| m.0);
        self.replace_rows(span, &lines.join("\n"), (target, col));
        true
    }
    pub(crate) fn can_indent(&self) -> bool {
        self.mode != PreviewMode::Reading
            && self.fences.block(self.cursor_row).is_none()
            && marker(&self.line_text(self.cursor_row)).is_some()
    }
    pub(crate) fn apply_ruler_list_indent(&mut self, delta: i16) -> bool {
        self.can_indent() && delta != 0 && self.list_action("indent", delta)
    }
    pub(super) fn list_action(&mut self, id: &str, delta: i16) -> bool {
        let rows = self
            .selection()
            .map_or(self.cursor_row..self.cursor_row + 1, |r| {
                r.start.0..r.end.0 + usize::from(r.end.1 != 0)
            });
        if rows.clone().any(|r| self.fences.block(r).is_some()) {
            return false;
        }
        let span = self.list_span(rows.clone());
        let mut lines: Vec<_> = span.clone().map(|r| self.line_text(r)).collect();
        let task = |s: &str| {
            ["- [ ] ", "- [x] ", "- [X] "]
                .iter()
                .any(|p| s.starts_with(p))
        };
        let remove = rows.clone().all(|r| {
            let s = lines[r - span.start].trim_start();
            match id {
                "list.bullet" => s.starts_with("- ") && !task(s),
                "list.numbered" => number(s).is_some(),
                "list.task" => task(s),
                _ => false,
            }
        });
        let old = self.line_text(self.cursor_row).chars().count();
        for r in rows.clone() {
            let line = &mut lines[r - span.start];
            let body = line.trim_start_matches(' ');
            let pad = line.len() - body.len();
            let prefix = marker(line).map_or(pad, |m| m.0);
            match id {
                "task.toggle" => {
                    if !task(body) {
                        return false;
                    }
                    let check = if body.starts_with("- [ ] ") { "x" } else { " " };
                    line.replace_range(pad + 3..pad + 4, check);
                }
                "indent" => {
                    if prefix == pad {
                        return false;
                    }
                    let len = pad.saturating_add_signed(delta as isize);
                    line.replace_range(..pad, &" ".repeat(len));
                }
                _ => {
                    let next = match id {
                        _ if remove => String::new(),
                        "list.bullet" => "- ".into(),
                        "list.task" => "- [ ] ".into(),
                        _ => format!("{}. ", r - rows.start + 1),
                    };
                    line.replace_range(pad..prefix, &next);
                }
            }
        }
        renumber(&mut lines);
        let new = lines
            .get(self.cursor_row - span.start)
            .map_or(old, |line| line.chars().count());
        let col = self
            .cursor_col
            .saturating_add_signed(new as isize - old as isize);
        self.replace_rows(span, &lines.join("\n"), (self.cursor_row, col));
        true
    }
}

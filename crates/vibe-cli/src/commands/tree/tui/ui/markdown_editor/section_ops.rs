#![deny(unsafe_code)]
use super::super::editor_chrome::contribution::{OutlineKind, OutlineNode};
use super::{MarkdownEditor, list_ops::renumber};
use std::ops::Range;

pub(super) fn heading(text: &str) -> Option<usize> {
    let body = text.trim_start_matches(' ');
    let n = body.bytes().take_while(|&b| b == b'#').count();
    (text.len() - body.len() < 4
        && (1..=6).contains(&n)
        && (body.len() == n || body[n..].starts_with([' ', '\t'])))
    .then_some(n)
}
pub(super) struct Outline {
    sections: Vec<Section>,
    nodes: std::cell::OnceCell<Vec<OutlineNode>>,
    pub(super) blanks: Vec<Range<usize>>,
    pub(super) tables: Vec<Range<usize>>,
}
struct Section {
    level: usize,
    lines: Range<usize>,
    bytes: Range<usize>,
    title: String,
}
fn tree(items: &mut &[Section], parent: usize) -> Vec<OutlineNode> {
    let mut nodes = Vec::new();
    while let Some((h, rest)) = items.split_first() {
        if h.level <= parent {
            break;
        }
        *items = rest;
        nodes.push(OutlineNode {
            kind: OutlineKind::Heading(h.level as u8),
            key: h
                .title
                .split_whitespace()
                .collect::<Vec<_>>()
                .join("-")
                .to_lowercase(),
            bytes: h.bytes.clone(),
            label: h.title.clone(),
            lines: h.lines.clone(),
            children: tree(items, h.level),
        });
    }
    nodes
}
impl MarkdownEditor {
    pub(super) fn document_outline(&self) -> &Outline {
        self.cached_outline.get_or_init(|| self.build_outline())
    }
    fn build_outline(&self) -> Outline {
        let mut blanks: Vec<Range<usize>> = Vec::new();
        let mut tables = Vec::new();
        let mut pipe_start = None;
        let mut sections: Vec<Section> = Vec::new();
        let mut open: Vec<usize> = Vec::new();
        let start = self.front_matter_end_line().map_or(0, |end| end + 1);
        for (row, slice) in self.doc.rope().lines().enumerate().skip(start) {
            if self.fences.block(row).is_some() {
                pipe_start = None;
                continue;
            }
            let text = std::borrow::Cow::from(slice);
            let line = text.trim_end_matches(['\r', '\n']);
            if line.trim_matches([' ', '\t']).is_empty() {
                if let Some(run) = blanks.last_mut()
                    && run.end == row
                {
                    run.end += 1;
                } else {
                    blanks.push(row..row + 1);
                }
            }
            if line.contains('|') && !super::table_ops::pipes(line).is_empty() {
                let start = *pipe_start.get_or_insert(row);
                if row == start + 1 && super::table_ops::table_header(&self.line_text(start), line)
                {
                    tables.push(start..row + 1);
                } else if let Some(table) = tables.last_mut()
                    && table.start == start
                {
                    table.end = row + 1;
                }
            } else {
                pipe_start = None;
            }
            let Some(level) = heading(line) else {
                continue;
            };
            while let Some(&i) = open.last()
                && sections[i].level >= level
            {
                sections[i].lines.end = row;
                sections[i].bytes.end = self.doc.rope().line_to_byte(row);
                open.pop();
            }
            open.push(sections.len());
            let title = line.trim_start()[level..].trim();
            let trimmed = title.trim_end_matches('#');
            let title = if trimmed.is_empty() || trimmed.ends_with(char::is_whitespace) {
                trimmed.trim_end()
            } else {
                title
            };
            sections.push(Section {
                level,
                lines: row..self.line_count(),
                bytes: self.doc.rope().line_to_byte(row)..self.doc.rope().len_bytes(),
                title: title.to_owned(),
            });
        }
        Outline {
            sections,
            nodes: Default::default(),
            tables,
            blanks,
        }
    }
    pub(super) fn section_tree(&self) -> Vec<OutlineNode> {
        let outline = self.document_outline();
        outline
            .nodes
            .get_or_init(|| tree(&mut outline.sections.as_slice(), 0))
            .clone()
    }
    pub(crate) fn current_heading_index(&self) -> Option<(usize, usize)> {
        let sections = &self.document_outline().sections;
        let n = sections.partition_point(|h| h.lines.start <= self.cursor_row);
        (n != 0).then_some((n, sections.len()))
    }
    pub(super) fn section_action(&mut self, id: &str) -> bool {
        let sections = &self.document_outline().sections;
        let Some(i) = sections
            .iter()
            .rposition(|h| h.lines.start <= self.cursor_row)
        else {
            return false;
        };
        let current = &sections[i];
        let mut rows = current.lines.clone();
        let mut caret = (self.cursor_row, self.cursor_col);
        let mut lines: Vec<String>;
        match id {
            "section.promote" | "section.demote" => {
                lines = rows.clone().map(|r| self.line_text(r)).collect();
                for h in sections[i..]
                    .iter()
                    .take_while(|h| rows.contains(&h.lines.start))
                {
                    let n = if id == "section.promote" {
                        (h.level - 1).max(1)
                    } else {
                        (h.level + 1).min(6)
                    };
                    let line = &mut lines[h.lines.start - rows.start];
                    let pad = line.len() - line.trim_start().len();
                    line.replace_range(pad..pad + h.level, &"#".repeat(n));
                    if h.lines.start == caret.0 && caret.1 > pad {
                        caret.1 = caret.1.saturating_add_signed(n as isize - h.level as isize);
                    }
                }
            }
            "section.move.up" | "section.move.down" => {
                let up = id == "section.move.up";
                let sibling = if up {
                    sections[..i]
                        .iter()
                        .rev()
                        .find(|h| h.level <= current.level)
                } else {
                    sections[i + 1..].iter().find(|h| h.level <= current.level)
                };
                let Some(other) = sibling.filter(|h| h.level == current.level) else {
                    return false;
                };
                rows = rows.start.min(other.lines.start)..rows.end.max(other.lines.end);
                // The final newline belongs to the file, not to the last subtree.
                if rows.end == self.line_count() && self.line_text(rows.end - 1).is_empty() {
                    rows.end -= 1;
                }
                let split = other.lines.start.max(current.lines.start) - rows.start;
                let mut chunk = Vec::new();
                lines = Vec::new();
                for r in rows.clone() {
                    if self.fences.block(r).is_some() {
                        renumber(&mut chunk);
                        lines.append(&mut chunk);
                        lines.push(self.line_text(r));
                    } else {
                        chunk.push(self.line_text(r));
                    }
                }
                renumber(&mut chunk);
                lines.append(&mut chunk);
                lines.rotate_left(split);
                caret.0 = if up {
                    caret.0 - split
                } else {
                    caret.0 + lines.len() - split
                };
            }
            _ => return false,
        }
        self.replace_rows(rows, &lines.join("\n"), caret);
        true
    }
}

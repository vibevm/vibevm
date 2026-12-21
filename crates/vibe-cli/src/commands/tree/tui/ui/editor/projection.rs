#![deny(unsafe_code)]
//! Edit permissions and mappings between document lines and virtual rows.

use std::ops::Range;

use super::EditDelta;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum EditPolicy {
    Editable,
    ReadOnly,
    EditableRegions(Vec<Range<usize>>),
}

impl EditPolicy {
    pub(crate) fn can_edit_range(&self, line_range: Range<usize>) -> bool {
        match self {
            Self::Editable => true,
            Self::ReadOnly => false,
            Self::EditableRegions(regions) => regions
                .iter()
                .any(|r| r.start <= line_range.start && line_range.end <= r.end),
        }
    }

    pub(crate) fn shift_after_delta(&mut self, delta: EditDelta) {
        let Self::EditableRegions(regions) = self else {
            return;
        };
        let line_diff = delta.new_end_line as isize - delta.old_end_line as isize;
        for r in regions {
            if r.start > delta.old_end_line {
                r.start = r.start.saturating_add_signed(line_diff);
                r.end = r.end.saturating_add_signed(line_diff);
            } else if r.end >= delta.start_line {
                r.end = r.end.saturating_add_signed(line_diff).max(r.start);
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum VirtualRow {
    DocLine(usize),
    Filler {
        label: String,
        height_index: usize,
    },
    BlockRow {
        owner_line: usize,
        block_id: u64,
        row_index: usize,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct VirtualInsert {
    /// None places the rows before the first document line.
    pub(crate) after_line: Option<usize>,
    pub(crate) rows: Vec<VirtualRow>,
}

pub(crate) trait VirtualRowProjection: Send + Sync {
    fn total_rows(&self, doc_lines: usize) -> usize;
    fn row_at(&self, doc_lines: usize, vrow: usize) -> Option<VirtualRow>;
    fn doc_line_to_vrow(&self, doc_lines: usize, doc_line: usize) -> usize;
    fn nearest_doc_line(&self, doc_lines: usize, vrow: usize) -> Option<usize>;
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct IdentityProjection;

impl VirtualRowProjection for IdentityProjection {
    fn total_rows(&self, doc_lines: usize) -> usize {
        doc_lines
    }

    fn row_at(&self, doc_lines: usize, vrow: usize) -> Option<VirtualRow> {
        (vrow < doc_lines).then_some(VirtualRow::DocLine(vrow))
    }

    fn doc_line_to_vrow(&self, doc_lines: usize, doc_line: usize) -> usize {
        doc_line.min(doc_lines)
    }

    fn nearest_doc_line(&self, doc_lines: usize, vrow: usize) -> Option<usize> {
        (doc_lines > 0).then(|| vrow.min(doc_lines - 1))
    }
}

#[derive(Clone, Debug)]
struct IndexedInsert {
    start_vrow: usize,
    insert: VirtualInsert,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct FillerMapProjection {
    inserts: Vec<IndexedInsert>,
    /// Inclusive cumulative row counts in the same order as `inserts`.
    prefix_rows: Vec<usize>,
}

impl FillerMapProjection {
    pub(crate) fn new(mut inserts: Vec<VirtualInsert>) -> Self {
        inserts.retain(|i| !i.rows.is_empty());
        // Stable ordering preserves the caller's row order at a shared anchor.
        inserts.sort_by_key(|i| i.after_line);
        inserts.dedup_by(|next, prev| {
            if next.after_line != prev.after_line {
                return false;
            }
            prev.rows.append(&mut next.rows);
            true
        });

        let mut map = Self::default();
        let mut count = 0;
        for insert in inserts {
            let preceding_lines = insert.after_line.map_or(0, |l| l.saturating_add(1));
            let start_vrow = preceding_lines.saturating_add(count);
            count += insert.rows.len();
            map.prefix_rows.push(count);
            map.inserts.push(IndexedInsert { start_vrow, insert });
        }
        map
    }

    fn preceding_rows(&self, n: usize) -> usize {
        self.prefix_rows[..n].last().copied().unwrap_or(0)
    }

    fn started_inserts(&self, vrow: usize) -> usize {
        self.inserts.partition_point(|i| i.start_vrow <= vrow)
    }
}

impl VirtualRowProjection for FillerMapProjection {
    fn total_rows(&self, doc_lines: usize) -> usize {
        self.doc_line_to_vrow(doc_lines, doc_lines)
    }

    fn doc_line_to_vrow(&self, doc_lines: usize, doc_line: usize) -> usize {
        let line = doc_line.min(doc_lines);
        let n = self
            .inserts
            .partition_point(|i| i.insert.after_line < Some(line));
        line.saturating_add(self.preceding_rows(n))
    }

    fn row_at(&self, doc_lines: usize, vrow: usize) -> Option<VirtualRow> {
        if vrow >= self.total_rows(doc_lines) {
            return None;
        }
        let n = self.started_inserts(vrow);
        if let Some(last) = self.inserts[..n].last() {
            if let Some(row) = last.insert.rows.get(vrow - last.start_vrow) {
                return Some(row.clone());
            }
        }
        Some(VirtualRow::DocLine(vrow - self.preceding_rows(n)))
    }

    fn nearest_doc_line(&self, doc_lines: usize, vrow: usize) -> Option<usize> {
        let last = doc_lines.checked_sub(1)?;
        Some(match self.row_at(doc_lines, vrow) {
            Some(VirtualRow::DocLine(line)) => line,
            Some(VirtualRow::BlockRow { owner_line, .. }) => owner_line.min(last),
            Some(VirtualRow::Filler { .. }) => {
                let index = self.started_inserts(vrow) - 1;
                self.inserts[index].insert.after_line.unwrap_or(0).min(last)
            }
            None => last,
        })
    }
}

#[cfg(test)]
#[path = "projection_tests.rs"]
mod projection_tests;

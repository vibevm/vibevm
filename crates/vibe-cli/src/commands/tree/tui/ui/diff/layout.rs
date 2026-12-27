#![deny(unsafe_code)]
use super::*;
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffLayout {
    SideBySideFull,
    SideBySideCompact,
    Unified,
    UnifiedCompact,
}
impl DiffLayout {
    pub fn for_width(inner: u16, mode: DiffViewMode) -> Self {
        match inner {
            116.. if mode != DiffViewMode::Unified => Self::SideBySideFull,
            80.. if mode != DiffViewMode::Unified => Self::SideBySideCompact,
            52.. => Self::Unified,
            _ => Self::UnifiedCompact,
        }
    }
    pub fn blame_width(self, inner: u16, checks: u16) -> u16 {
        match self {
            Self::SideBySideFull if inner >= 116 => {
                if checks > 0 {
                    10
                } else {
                    20
                }
            }
            Self::SideBySideFull | Self::SideBySideCompact => 0,
            _ => match inner.saturating_sub(checks) {
                72.. => 20,
                24.. => 10,
                3.. => 1,
                _ => 0,
            },
        }
    }
    pub fn split(self) -> bool {
        matches!(self, Self::SideBySideFull | Self::SideBySideCompact)
    }
    pub fn code_each(self, width: u16) -> u16 {
        match self {
            Self::SideBySideFull => width.saturating_sub(13) / 2,
            Self::SideBySideCompact => width.saturating_sub(8) / 2,
            Self::Unified => width.saturating_sub(11),
            Self::UnifiedCompact => width.saturating_sub(6),
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoldBlock {
    pub start_old: usize,
    pub start_new: usize,
    pub line_count: usize,
    pub expanded: bool,
}
#[derive(Debug, Default, Clone)]
pub struct FoldableContext {
    pub expanded: BTreeSet<usize>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffRow {
    HunkHeader(usize),
    Fold {
        start: usize,
        block: FoldBlock,
    },
    CodePair {
        row_id: usize,
        old_idx: Option<usize>,
        new_idx: Option<usize>,
        kind: DiffKind,
    },
}
#[derive(Debug, Default, Clone)]
pub struct DiffProjection {
    pub rows: Vec<DiffRow>,
}
impl DiffProjection {
    // Keep source indices for hit testing, blame and hunk navigation; byte ranges
    // select the painted fragment independently on each side of a split diff.
    pub(super) fn wrap(
        &mut self,
        doc: &DiffDocument,
        width: u16,
    ) -> Vec<[std::ops::Range<usize>; 2]> {
        use unicode_segmentation::UnicodeSegmentation;
        use unicode_width::UnicodeWidthStr;
        let chunks = |text: &str| {
            let mut out = Vec::new();
            let mut start = 0;
            let mut used = 0;
            for (i, g) in text.grapheme_indices(true) {
                let size = if g == "\t" {
                    4
                } else if g.chars().any(char::is_control) {
                    1
                } else {
                    g.width()
                };
                if used > 0 && used + size > usize::from(width) {
                    out.push(start..i);
                    start = i;
                    used = 0;
                }
                used += size;
            }
            out.push(start..text.len());
            out
        };
        let mut segments = Vec::new();
        for row in std::mem::take(&mut self.rows) {
            if let DiffRow::CodePair {
                old_idx, new_idx, ..
            } = row
            {
                let left = old_idx
                    .map(|i| chunks(&doc.old[i].text))
                    .unwrap_or_default();
                let right = new_idx
                    .map(|i| chunks(&doc.new[i].text))
                    .unwrap_or_default();
                for i in 0..left.len().max(right.len()) {
                    self.rows.push(row);
                    segments.push([
                        left.get(i).cloned().unwrap_or_default(),
                        right.get(i).cloned().unwrap_or_default(),
                    ]);
                }
            } else {
                self.rows.push(row);
                segments.push([0..0, 0..0]);
            }
        }
        segments
    }
    pub fn build(
        doc: &DiffDocument,
        layout: DiffLayout,
        context: usize,
        folds: &FoldableContext,
    ) -> Self {
        let mut out = Self::default();
        let mut pos = 0;
        for (i, c) in doc.changes.iter().enumerate() {
            out.context(doc, pos, c.pairs.start, context, folds);
            out.rows.push(DiffRow::HunkHeader(i));
            if layout.split() {
                for id in c.pairs.clone() {
                    out.code(doc, id);
                }
            } else {
                for id in c.pairs.clone() {
                    let p = doc.pairs[id];
                    if p.old_idx.is_some() {
                        out.rows.push(DiffRow::CodePair {
                            row_id: id,
                            old_idx: p.old_idx,
                            new_idx: None,
                            kind: DiffKind::Removed,
                        });
                    }
                }
                for id in c.pairs.clone() {
                    let p = doc.pairs[id];
                    if p.new_idx.is_some() {
                        out.rows.push(DiffRow::CodePair {
                            row_id: id,
                            old_idx: None,
                            new_idx: p.new_idx,
                            kind: DiffKind::Added,
                        });
                    }
                }
            }
            pos = c.pairs.end;
        }
        out.context(doc, pos, doc.pairs.len(), context, folds);
        out
    }
    fn code(&mut self, doc: &DiffDocument, row_id: usize) {
        let Pair {
            old_idx,
            new_idx,
            kind,
        } = doc.pairs[row_id];
        self.rows.push(DiffRow::CodePair {
            row_id,
            old_idx,
            new_idx,
            kind,
        });
    }
    fn context(
        &mut self,
        doc: &DiffDocument,
        a: usize,
        b: usize,
        n: usize,
        folds: &FoldableContext,
    ) {
        let n = n.min(50);
        if b - a <= 2 * n {
            for i in a..b {
                self.code(doc, i);
            }
            return;
        }
        for i in a..a + n {
            self.code(doc, i);
        }
        let (old, new) = doc.coordinates(doc.pairs[a + n]);
        let expanded = folds.expanded.contains(&a);
        self.rows.push(DiffRow::Fold {
            start: a,
            block: FoldBlock {
                start_old: old.unwrap_or_default(),
                start_new: new.unwrap_or_default(),
                line_count: b - a - 2 * n,
                expanded,
            },
        });
        for i in (if expanded { a + n } else { b - n })..b {
            self.code(doc, i);
        }
    }
}

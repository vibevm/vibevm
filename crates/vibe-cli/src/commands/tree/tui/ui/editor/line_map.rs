#![deny(unsafe_code)]
//! S-34. Pair indexes describe the published snapshot. Only the displayed hunk
//! spans track subsequent edits; check the publication key before mutating.
use super::super::diff::{
    DEFAULT_DIFF_MAX_BYTES, DEFAULT_DIFF_MAX_LINES, DiffDocument, DiffLimitState,
    HARD_DIFF_MAX_BYTES, WhitespaceMode,
};
use super::{
    anchors::{self, Bias, Edit, Shifted, Unit},
    right_margin::{MarginMarker, MarkKind},
};
use crate::commands::tree::tui::theme::Role;
use ropey::Rope;
use std::ops::Range;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompareBase {
    Head {
        oid: Option<String>,
    },
    Index {
        digest: Option<[u8; 32]>,
    },
    Branch {
        name: String,
        oid: String,
    },
    Revision {
        spec: String,
        oid: String,
    },
    LocalHistory {
        id: i64,
        sha256: [u8; 32],
        label: String,
    },
    Disk {
        sha256: [u8; 32],
    },
    BeforeExternal {
        id: Option<i64>,
        sha256: [u8; 32],
    },
}
impl Default for CompareBase {
    fn default() -> Self {
        Self::Head { oid: None }
    }
}
impl CompareBase {
    pub fn identity(&self) -> String {
        match self {
            Self::Head { oid } => format!("head:{oid:?}"),
            Self::Index { digest } => format!("index:{digest:02x?}"),
            Self::Branch { name, oid } => format!("branch:{}:{name}:{oid}", name.len()),
            Self::Revision { spec, oid } => format!("revision:{}:{spec}:{oid}", spec.len()),
            Self::LocalHistory { id, sha256, label } => {
                format!("history:{id}:{sha256:02x?}:{label}")
            }
            Self::Disk { sha256 } => format!("disk:{sha256:02x?}"),
            Self::BeforeExternal { id, sha256 } => format!("external:{id:?}:{sha256:02x?}"),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineMapKey {
    pub doc_epoch: u64,
    pub doc_version: u64,
    pub base_id: String,
    pub cl_revision: u64,
}
impl LineMapKey {
    pub fn new(doc_epoch: u64, doc_version: u64, base: &CompareBase, cl_revision: u64) -> Self {
        Self {
            doc_epoch,
            doc_version,
            base_id: base.identity(),
            cl_revision,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LineMapStatus {
    Ready,
    Binary,
    TooLarge { max_bytes: usize, max_lines: usize },
    Unavailable(String),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineMapHunkKind {
    Added,
    Modified,
    DeletedBetween,
    WhitespaceOnly,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineMapHunk {
    pub id: usize,
    pub old_lines: Range<usize>,
    pub new_lines: Range<usize>,
    pub new_bytes: Range<usize>,
    pub kind: LineMapHunkKind,
    pub whitespace_only: bool,
    pub stale: bool,
}
impl LineMapHunk {
    fn line(&self) -> usize {
        self.new_lines
            .start
            .saturating_sub(usize::from(self.new_lines.is_empty()))
    }
}
#[derive(Debug, Clone)]
pub struct LineMap {
    pub base: CompareBase,
    pub key: LineMapKey,
    pub status: LineMapStatus,
    pub hunks: Vec<LineMapHunk>,
    old: Vec<Option<usize>>,
    new: Vec<Option<usize>>,
}
fn offsets(text: &str) -> Vec<usize> {
    let mut starts = vec![0];
    for line in text.split_inclusive('\n') {
        starts.push(starts.last().unwrap() + line.len());
    }
    starts
}
fn nearest(index: &[Option<usize>], line: usize) -> usize {
    let line = line.min(index.len().saturating_sub(1));
    for distance in 0..index.len() {
        if let Some(i) = line
            .checked_sub(distance)
            .and_then(|i| index[i])
            .or_else(|| index.get(line + distance).copied().flatten())
        {
            return i;
        }
    }
    0
}
impl LineMap {
    pub fn compute(
        base: CompareBase,
        key: LineMapKey,
        old_text: &str,
        new_text: &str,
        show_anyway: bool,
    ) -> Self {
        let mut map = Self {
            base,
            key,
            status: LineMapStatus::Ready,
            hunks: vec![],
            old: vec![],
            new: vec![],
        };
        if map.key.base_id != map.base.identity() {
            map.status = LineMapStatus::Unavailable("comparison base changed".into());
            return map;
        }
        let doc = match DiffDocument::compare(old_text, new_text, WhitespaceMode::None, show_anyway)
        {
            DiffLimitState::Ready(doc) => doc,
            other => {
                map.status = match other {
                    DiffLimitState::Binary => LineMapStatus::Binary,
                    DiffLimitState::TooLarge { hard_capped, .. } => LineMapStatus::TooLarge {
                        max_bytes: if hard_capped {
                            HARD_DIFF_MAX_BYTES
                        } else {
                            DEFAULT_DIFF_MAX_BYTES
                        },
                        max_lines: if hard_capped {
                            usize::MAX
                        } else {
                            DEFAULT_DIFF_MAX_LINES
                        },
                    },
                    DiffLimitState::Loading(s) | DiffLimitState::Empty(s) => {
                        LineMapStatus::Unavailable(s)
                    }
                    DiffLimitState::Ready(_) => unreachable!(),
                };
                return map;
            }
        };
        map.old = vec![None; doc.old.len()];
        map.new = vec![None; doc.new.len()];
        for pair in &doc.pairs {
            if let (Some(a), Some(b)) = (pair.old_idx, pair.new_idx) {
                map.old[a] = Some(b);
                map.new[b] = Some(a);
            }
        }
        let old_offsets = offsets(old_text);
        let new_offsets = offsets(new_text);
        for (id, block) in doc.changes.iter().enumerate() {
            // Unified headers count from one except for empty gaps.
            let range = |start: usize, count: usize| {
                let i = start - usize::from(count > 0);
                i..i + count
            };
            let old_lines = range(block.start_old, block.old_count);
            let new_lines = range(block.start_new, block.new_count);
            let new_bytes = new_offsets[new_lines.start]..new_offsets[new_lines.end];
            let whitespace_only = block.old_count == block.new_count
                && matches!(DiffDocument::compare(
                &old_text[old_offsets[old_lines.start]..old_offsets[old_lines.end]],
                &new_text[new_bytes.clone()],WhitespaceMode::All,show_anyway),DiffLimitState::Ready(d) if d.changes.is_empty());
            use LineMapHunkKind::*;
            let kind = if old_lines.is_empty() {
                Added
            } else if new_lines.is_empty() {
                DeletedBetween
            } else if whitespace_only {
                WhitespaceOnly
            } else {
                Modified
            };
            map.hunks.push(LineMapHunk {
                id,
                old_lines,
                new_lines,
                new_bytes,
                kind,
                whitespace_only,
                stale: false,
            });
        }
        map
    }
    pub fn old_to_new(&self, line: usize) -> Option<usize> {
        self.old.get(line).copied().flatten()
    }
    pub fn new_to_old(&self, line: usize) -> Option<usize> {
        self.new.get(line).copied().flatten()
    }
    pub fn old_to_new_nearest(&self, line: usize) -> usize {
        nearest(&self.old, line)
    }
    pub fn new_to_old_nearest(&self, line: usize) -> usize {
        nearest(&self.new, line)
    }
    pub fn hunk_at_new_line(&self, line: usize) -> Option<&LineMapHunk> {
        self.hunks
            .iter()
            .find(|h| h.new_lines.contains(&line))
            .or_else(|| self.hunks.iter().find(|h| h.line() == line))
    }
    pub fn next_hunk_line(&self, current_line: usize, forward: bool) -> Option<usize> {
        let lines = self.hunks.iter().map(LineMapHunk::line);
        if forward {
            lines.filter(|&l| l > current_line).min()
        } else {
            lines.filter(|&l| l < current_line).max()
        }
    }
    pub fn change_lines(&self) -> Vec<(usize, LineMapHunkKind)> {
        self.hunks
            .iter()
            .flat_map(|h| {
                (h.line()..h.line() + h.new_lines.len().max(1)).map(move |line| (line, h.kind))
            })
            .collect()
    }
    pub fn overview_markers(
        &self,
        role_added: Role,
        role_modified: Role,
        role_deleted: Role,
    ) -> Vec<MarginMarker> {
        self.change_lines()
            .into_iter()
            .map(|(line, kind)| {
                let role = match kind {
                    LineMapHunkKind::Added => role_added,
                    LineMapHunkKind::DeletedBetween => role_deleted,
                    _ => role_modified,
                };
                MarginMarker::new(line, role, MarkKind::Change)
            })
            .collect()
    }
    pub fn has_stale(&self) -> bool {
        self.hunks.iter().any(|h| h.stale)
    }
    /// `rope` is the buffer immediately after this splice.
    pub fn apply_edit(&mut self, edit: &Edit<'_>, rope: &Rope) {
        for h in &mut self.hunks {
            h.stale |= edit.rec.start_byte <= h.new_bytes.end
                && edit.rec.old_end_byte >= h.new_bytes.start;
            h.new_bytes = match anchors::shift(
                h.new_bytes.clone(),
                Unit::Bytes,
                (Bias::Left, Bias::Right),
                edit,
            ) {
                Shifted::Live(r) => r,
                Shifted::Deleted { at, .. } => at..at,
            };
            let start = rope.byte_to_line(h.new_bytes.start);
            let end = if h.new_bytes.is_empty() {
                start
            } else {
                rope.byte_to_line(h.new_bytes.end - 1) + 1
            };
            h.new_lines = start..end;
        }
    }
}

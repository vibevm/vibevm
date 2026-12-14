//! Bounded navigation history and a serializable per-repository preference model.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::SlotRootAnchor;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotHistory {
    entries: Vec<SlotRootAnchor>,
    position: usize,
    capacity: usize,
}
impl Default for SlotHistory {
    fn default() -> Self {
        Self::new(64)
    }
}
impl SlotHistory {
    pub fn new(capacity: usize) -> Self {
        Self {
            entries: Vec::new(),
            position: 0,
            capacity: capacity.max(1),
        }
    }
    pub fn push(&mut self, anchor: SlotRootAnchor) {
        self.entries.truncate(self.position + 1);
        if self.entries.get(self.position) == Some(&anchor) {
            return;
        }
        self.entries.push(anchor);
        if self.entries.len() > self.capacity {
            self.entries.remove(0);
        }
        self.position = self.entries.len() - 1;
    }
    pub fn back(&mut self) -> Option<&SlotRootAnchor> {
        if self.position == 0 {
            return None;
        }
        self.position -= 1;
        self.entries.get(self.position)
    }
    pub fn forward(&mut self) -> Option<&SlotRootAnchor> {
        if self.position + 1 >= self.entries.len() {
            return None;
        }
        self.position += 1;
        self.entries.get(self.position)
    }
    pub fn entries(&self) -> &[SlotRootAnchor] {
        &self.entries
    }
    pub fn position(&self) -> usize {
        self.position
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SlotViewKind {
    #[default]
    List,
    Columns,
    Bricks,
    Treemap,
}

impl SlotViewKind {
    pub fn next(self) -> Self {
        match self {
            Self::List => Self::Columns,
            Self::Columns => Self::Bricks,
            Self::Bricks => Self::Treemap,
            Self::Treemap => Self::List,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RepoSlotMemory {
    pub view_mode: SlotViewKind,
    pub tree_columns: u8,
    pub sort_key: String,
    pub expanded_ids: BTreeSet<String>,
    pub slot_linked: bool,
}
impl Default for RepoSlotMemory {
    fn default() -> Self {
        Self {
            view_mode: Default::default(),
            tree_columns: 2,
            sort_key: "name".into(),
            expanded_ids: Default::default(),
            slot_linked: true,
        }
    }
}

/// Keys are canonical git_common_dir strings supplied by the repository layer.
/// Canonicalization and persistence intentionally belong to the caller.
pub type RepoSlotMemoryMap = BTreeMap<String, RepoSlotMemory>;

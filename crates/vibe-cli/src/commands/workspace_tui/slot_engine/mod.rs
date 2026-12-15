//! In-memory state shared by Files, Worktrees and Branches panels.
#![allow(dead_code, reason = "Core consumed by subsequent panel integration")]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

pub mod actions;
pub mod columns;
pub mod history;
pub mod marks;
#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SlotKind {
    Places,
    Branches,
    Files,
    Changes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotTabHost {
    Files,
    Worktrees,
    Branches,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum B5Violation {
    DualFilesForbiddenOutsideFilesTab,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SlotRootAnchor {
    RepoRoot {
        common_dir: PathBuf,
        repo_name: String,
    },
    PlaceNode {
        common_dir: PathBuf,
        place_id: String,
        place_label: String,
        branch: Option<String>,
        path: PathBuf,
    },
    BranchNode {
        common_dir: PathBuf,
        full_ref: String,
        name: String,
    },
    Directory {
        path: PathBuf,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RightSlotMode {
    Provider(SlotKind),
    QuickPreview,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SlotLinkState {
    pub linked: bool,
    pub relative_subdir: PathBuf,
}

impl SlotLinkState {
    /// Roots must be resolved checkout identities supplied by the caller.
    /// Navigation within a checkout retains the relative directory; crossing
    /// checkout boundaries explicitly breaks the cursor-following link.
    pub fn manual_navigation(&mut self, old_root: &Path, new_root: &Path, dir: &Path) {
        if old_root != new_root {
            self.linked = false;
        }
        self.relative_subdir = dir
            .strip_prefix(new_root)
            .ok()
            .filter(|p| {
                p.components()
                    .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
            })
            .map(Path::to_path_buf)
            .unwrap_or_default();
    }

    /// The caller supplies a cached directory predicate; the core performs no I/O.
    /// An unlinked slot must stay at its manually selected location.
    pub fn follow_place(
        &mut self,
        root: &Path,
        is_dir: impl FnOnce(&Path) -> bool,
    ) -> Option<PathBuf> {
        if !self.linked {
            return None;
        }
        let safe_relative = self
            .relative_subdir
            .components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
        let candidate = root.join(&self.relative_subdir);
        if safe_relative && (self.relative_subdir.as_os_str().is_empty() || is_dir(&candidate)) {
            Some(candidate)
        } else {
            self.relative_subdir.clear();
            Some(root.to_path_buf())
        }
    }

    pub fn relink(&mut self) {
        self.linked = true;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotState {
    pub kind: SlotKind,
    pub root_anchor: SlotRootAnchor,
    pub cursor: Option<String>,
    pub view_mode: history::SlotViewKind,
    pub history: history::SlotHistory,
}

impl SlotState {
    pub fn new(kind: SlotKind, root_anchor: SlotRootAnchor) -> Self {
        let mut history = history::SlotHistory::default();
        history.push(root_anchor.clone());
        Self {
            kind,
            root_anchor,
            cursor: None,
            view_mode: Default::default(),
            history,
        }
    }
    pub fn enter_node(&mut self, anchor: SlotRootAnchor) {
        self.history.push(anchor.clone());
        self.root_anchor = anchor;
        self.cursor = None;
    }
    /// Providers resolve the logical parent (not necessarily a filesystem parent).
    pub fn go_up(&mut self, parent: SlotRootAnchor) {
        self.enter_node(parent);
    }
    pub fn history_back(&mut self) -> bool {
        let Some(anchor) = self.history.back().cloned() else {
            return false;
        };
        self.root_anchor = anchor;
        self.cursor = None;
        true
    }
    pub fn history_forward(&mut self) -> bool {
        let Some(anchor) = self.history.forward().cloned() else {
            return false;
        };
        self.root_anchor = anchor;
        self.cursor = None;
        true
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DualSlotState {
    pub host: SlotTabHost,
    pub left: SlotState,
    pub right: SlotState,
    pub focus: usize,
    pub quick_preview: bool,
    pub link: SlotLinkState,
    pub marks: marks::MarkShelf,
    pub tree_columns: u8,
}

impl DualSlotState {
    fn new(host: SlotTabHost, left: SlotState, right: SlotState, linked: bool) -> Self {
        Self {
            host,
            left,
            right,
            focus: 0,
            quick_preview: false,
            link: SlotLinkState {
                linked,
                ..Default::default()
            },
            marks: Default::default(),
            tree_columns: 2,
        }
    }
    pub fn for_files(left_dir: PathBuf, right_dir: PathBuf) -> Self {
        Self::new(
            SlotTabHost::Files,
            SlotState::new(
                SlotKind::Files,
                SlotRootAnchor::Directory { path: left_dir },
            ),
            SlotState::new(
                SlotKind::Files,
                SlotRootAnchor::Directory { path: right_dir },
            ),
            false,
        )
    }
    pub fn for_worktrees(
        common_dir: PathBuf,
        repo_name: String,
        initial_place_dir: PathBuf,
    ) -> Self {
        Self::new(
            SlotTabHost::Worktrees,
            SlotState::new(
                SlotKind::Places,
                SlotRootAnchor::RepoRoot {
                    common_dir,
                    repo_name,
                },
            ),
            SlotState::new(
                SlotKind::Files,
                SlotRootAnchor::Directory {
                    path: initial_place_dir,
                },
            ),
            true,
        )
    }
    pub fn for_branches(common_dir: PathBuf, repo_name: String) -> Self {
        let anchor = SlotRootAnchor::RepoRoot {
            common_dir,
            repo_name,
        };
        Self::new(
            SlotTabHost::Branches,
            SlotState::new(SlotKind::Branches, anchor.clone()),
            SlotState::new(SlotKind::Places, anchor),
            false,
        )
    }
    /// Slot indices are 0 (left) and 1 (right).
    pub fn set_slot_kind(&mut self, slot: usize, kind: SlotKind) -> Result<(), B5Violation> {
        let (target, other) = if slot == 0 {
            (&mut self.left, &self.right)
        } else {
            (&mut self.right, &self.left)
        };
        if self.host != SlotTabHost::Files
            && kind == SlotKind::Files
            && other.kind == SlotKind::Files
        {
            return Err(B5Violation::DualFilesForbiddenOutsideFilesTab);
        }
        target.kind = kind;
        Ok(())
    }
    pub fn cycle_slot_kind(&mut self, slot: usize) {
        let mut kind = if slot == 0 {
            self.left.kind
        } else {
            self.right.kind
        };
        loop {
            kind = match kind {
                SlotKind::Places => SlotKind::Branches,
                SlotKind::Branches => SlotKind::Files,
                SlotKind::Files => SlotKind::Changes,
                SlotKind::Changes => SlotKind::Places,
            };
            if self.set_slot_kind(slot, kind).is_ok() {
                break;
            }
        }
    }
    pub fn toggle_focus(&mut self) {
        self.focus = usize::from(self.focus == 0);
    }
    pub fn swap_slots(&mut self) {
        std::mem::swap(&mut self.left, &mut self.right);
        self.toggle_focus();
    }
    pub fn right_mode(&self) -> RightSlotMode {
        if self.quick_preview {
            RightSlotMode::QuickPreview
        } else {
            RightSlotMode::Provider(self.right.kind)
        }
    }
    pub fn active_root_anchor(&self) -> &SlotRootAnchor {
        if self.focus == 0 {
            &self.left.root_anchor
        } else {
            &self.right.root_anchor
        }
    }
}

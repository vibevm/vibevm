#![deny(unsafe_code)]
//! Bounded return snapshots, ready for cross-screen navigation integration.
#![allow(dead_code, reason = "Cross-screen integration follows in Wave 3B")]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::{Screen, slot_engine::DualSlotState};
use std::path::PathBuf;

pub(crate) const MAX_RETURN_DEPTH: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NavReturnReason {
    Pane(u32),
    OpenInFiles,
    OpenCommit,
    OpenProjectTree,
    AboveRepoToRepos,
    SearchJump,
    BranchPlaceSwitch,
    FileToWorktree,
    ScreenJump,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NavReturnFrame {
    pub screen: Screen,
    pub reason: NavReturnReason,
    pub dual: Option<DualSlotState>,
    pub filter: String,
    pub columns_mode: bool,
    pub common_dir: Option<PathBuf>,
    pub selected_path: Option<PathBuf>,
    pub selected_branch: Option<String>,
    pub files_left: Option<PathBuf>,
    pub files_right: Option<PathBuf>,
    pub files_focus: usize,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct NavReturnStack {
    frames: Vec<NavReturnFrame>,
}
impl NavReturnStack {
    pub(crate) fn push(&mut self, frame: NavReturnFrame) {
        if self.peek() == Some(&frame) {
            return;
        }
        self.frames.push(frame);
        if self.frames.len() > MAX_RETURN_DEPTH {
            self.frames.remove(0);
        }
    }
    pub(crate) fn pop(&mut self) -> Option<NavReturnFrame> {
        self.frames.pop()
    }
    pub(crate) fn peek(&self) -> Option<&NavReturnFrame> {
        self.frames.last()
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }
    pub(crate) fn len(&self) -> usize {
        self.frames.len()
    }
    pub(crate) fn clear(&mut self) {
        self.frames.clear();
    }
}

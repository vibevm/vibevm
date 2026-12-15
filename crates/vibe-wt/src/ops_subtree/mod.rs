specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use serde::{Deserialize, Serialize};
mod accumulate;
mod own_replay;
pub(crate) mod own_session;
mod selection;
use crate::git_client::ConflictEntry;
pub use accumulate::*;
pub use own_replay::*;
pub use selection::*;
use std::path::PathBuf;
mod copy;
mod frontier;
mod move_op;
mod symlink;
pub use copy::*;
pub use frontier::recover_pending_subtree_op;
pub use move_op::*;

/// Deterministic interruption points for recovery witnesses.
/// ```
/// assert_eq!(vibe_wt::ops_subtree::SubtreeOpFailpoint::default(), vibe_wt::ops_subtree::SubtreeOpFailpoint::None);
/// ```
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq)]
pub enum SubtreeOpFailpoint {
    #[default]
    None,
    AfterFirstCopyWorktree,
    AfterFirstSymlinkReplaced,
    AfterSymlinkUnlinkBeforeRename,
    CrashAfterSymlinkUnlinkBeforeRenameLeaveOnDisk,
    AfterFirstMoveRefCas,
    CrashAfterMoveRefCasBeforeMarkerPersist,
    CrashAfterFamilyPublishBeforeMarkerPersist,
    BeforeFamilyPublish,
    BeforeJournalRecord,
    AfterJournalAppendRunZeroGcThenReturnErr,
    AfterJournalAppendCorruptProbeUnknown,
    FailBeforeJournalAndFailRollbackOnce,
    FailRollbackAfterFamilyRestore,
    FailRollbackAfterFirstRefRestore,
    FailCopyRollbackAfterWorktreeRemove,
    PauseAfterPreflightBeforeLease,
}

/// Choose physical place lineage or logical branch lineage.
/// ```
/// use vibe_wt::ops_subtree::SubtreeBy;
/// assert_ne!(SubtreeBy::Place, SubtreeBy::Branch);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SubtreeBy {
    /// Include descendant places and their resident branches.
    Place,
    /// Include descendant logical branches.
    Branch,
}
/// Preserve ancestry or accumulate cut-off ancestry into bridge commits.
/// ```
/// use vibe_wt::ops_subtree::SubtreeStrategy;
/// assert_ne!(SubtreeStrategy::AsIs, SubtreeStrategy::Accumulate);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SubtreeStrategy {
    /// Retain the existing commit graph.
    AsIs,
    /// Rewrite owned history with accumulated entry points.
    Accumulate,
    /// Replay first-parent owned changes onto the destination.
    Own,
}

/// Move options with opt-in catch-up replay.
/// ```
/// assert!(!vibe_wt::ops_subtree::SubtreeCatchUpOptions::default().catch_up);
/// ```
#[derive(Debug, Clone, Default)]
pub struct SubtreeCatchUpOptions {
    pub base: SubtreeMoveOptions,
    pub catch_up: bool,
}
/// A durable conflict and the independent branches already replayed.
/// ```
/// let _: Option<vibe_wt::ops_subtree::SubtreeOwnConflictReport> = None;
/// ```
#[derive(Debug, Clone, Serialize)]
pub struct SubtreeOwnConflictReport {
    pub session_id: String,
    pub halted_branch: String,
    pub halted_worktree: PathBuf,
    pub skipped_descendants: Vec<String>,
    pub completed_branches: Vec<String>,
    #[serde(serialize_with = "own_session::serialize_conflicts")]
    pub conflicts: Vec<ConflictEntry>,
}
/// Replay completion or a resumable conflict.
/// ```
/// let _: Option<vibe_wt::ops_subtree::SubtreeReplayOutcome> = None;
/// ```
#[derive(Debug, Clone, Serialize)]
pub enum SubtreeReplayOutcome {
    Completed(SubtreeMoveReport),
    CopyCompleted(SubtreeCopyReport),
    HaltedOnConflict(SubtreeOwnConflictReport),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(crate) enum OwnPhase {
    Replaying,
    Publishing,
    CommittedCleanup,
    Aborting,
    AbortedCleanup,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct QueuedConflictBranch {
    pub index: usize,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct OwnBranch {
    pub source: SelectedBranch,
    pub name: String,
    pub path: Option<PathBuf>,
    pub commits: Vec<String>,
    pub cursor: usize,
    pub base: Option<String>,
    pub tip: Option<String>,
    pub done: bool,
    pub shelf: Option<String>,
    pub captured: bool,
    pub restored: bool,
    pub restore_conflicted: bool,
    pub dirty_fingerprint: Option<String>,
    pub before_fingerprint: Option<String>,
    pub backup_ref: Option<String>,
    pub published: bool,
    pub mutated: bool,
    pub copy_entry: Option<CopiedBranchEntry>,
}

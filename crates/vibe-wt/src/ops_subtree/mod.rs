specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use serde::{Deserialize, Serialize};
mod accumulate;
mod selection;
pub use accumulate::*;
pub use selection::*;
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
}

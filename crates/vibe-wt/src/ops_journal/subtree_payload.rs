//! One inverse and one durable recovery cursor for a whole subtree.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;

/// A branch created by subtree copy.
/// ```
/// use vibe_wt::ops_journal::SubtreeCopiedBranchUndo;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubtreeCopiedBranchUndo {
    pub branch: String,
    pub created_oid: String,
    pub worktree_path: Option<PathBuf>,
    pub place_id: Option<String>,
    pub slot: Option<u32>,
}
/// Historical branch tip and lineage before a subtree move.
/// ```
/// use vibe_wt::ops_journal::SubtreeBranchMoveUndo;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubtreeBranchMoveUndo {
    pub branch: String,
    pub before_oid: String,
    pub after_oid: String,
    pub backup_ref: Option<String>,
    pub before_logical_parent: Option<String>,
    pub before_merge_target: Option<String>,
    pub before_fork_frontier: Vec<String>,
    pub worktree_path: Option<PathBuf>,
}
/// Physical parent edge changed by a move.
/// ```
/// use vibe_wt::ops_journal::SubtreePlaceEdgeUndo;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubtreePlaceEdgeUndo {
    pub place_id: String,
    pub before_parent_place: Option<String>,
    pub after_parent_place: Option<String>,
}
/// Complete inverse, stored in a single history entry.
/// ```
/// use vibe_wt::ops_journal::SubtreeUndoPayload;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SubtreeUndoPayload {
    Copy {
        target_branch: String,
        strategy: String,
        copied: Vec<SubtreeCopiedBranchUndo>,
    },
    Move {
        target_branch: String,
        strategy: String,
        moved_branches: Vec<SubtreeBranchMoveUndo>,
        moved_places: Vec<SubtreePlaceEdgeUndo>,
    },
}
/// Kind checked against the selected history entry on recovery.
/// ```
/// use vibe_wt::ops_journal::SubtreeUndoRecoveryKind;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SubtreeUndoRecoveryKind {
    Copy,
    Move,
}
/// Write-ahead intent and durable completion across Git and family publication.
/// ```
/// use vibe_wt::ops_journal::PendingSubtreeUndoMarker;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingSubtreeUndoMarker {
    pub op_id: String,
    pub kind: SubtreeUndoRecoveryKind,
    pub in_flight_worktree: Option<PathBuf>,
    pub removed_worktrees: BTreeSet<PathBuf>,
    pub completed_worktrees: BTreeSet<PathBuf>,
    pub in_flight_ref: Option<String>,
    pub completed_refs: BTreeSet<String>,
    pub family_published: bool,
    pub journal_stamped: bool,
}
/// Inspect recovery without creating directories or locks.
/// ```
/// let _ = vibe_wt::ops_journal::read_pending_subtree_undo_readonly;
/// ```
pub fn read_pending_subtree_undo_readonly(
    common: &Path,
) -> WtResult<Option<PendingSubtreeUndoMarker>> {
    branch_payload::read(common, "subtree-undo")
}
pub(crate) fn write_pending_subtree_undo(
    common: &Path,
    m: &PendingSubtreeUndoMarker,
) -> WtResult<()> {
    branch_payload::write(common, "subtree-undo", m)
}
pub(crate) fn clear_pending_subtree_undo(common: &Path) -> WtResult<()> {
    branch_payload::clear(common, "subtree-undo")
}

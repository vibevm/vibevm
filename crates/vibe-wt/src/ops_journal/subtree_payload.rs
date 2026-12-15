//! One inverse and one durable recovery cursor for a whole subtree.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use std::collections::BTreeMap;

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
    #[serde(default)]
    pub before_fork_confidence: Option<crate::family::ForkConfidence>,
    #[serde(default)]
    pub restored_dirty_fingerprint: Option<String>,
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
    #[serde(default)]
    pub dirty_undo_shelves: BTreeMap<String, String>,
    #[serde(default)]
    pub dirty_undo_restored: BTreeSet<String>,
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

/// Planned ref transition, retained until recovery verifies its inverse.
/// ```
/// use vibe_wt::ops_journal::PendingSubtreeRefRecord;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingSubtreeRefRecord {
    pub branch: String,
    pub before_oid: Option<String>,
    pub after_oid: String,
    pub rollback_done: bool,
}
/// Copied checkout ownership and restartable removal ledger.
/// ```
/// use vibe_wt::ops_journal::PendingSubtreeWorktreeRecord;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingSubtreeWorktreeRecord {
    pub path: PathBuf,
    pub branch: String,
    pub slot: Option<u32>,
    pub owner_token: String,
    pub dir_id: Option<(u64, u64)>,
    pub worktree_removed: bool,
    pub rollback_done: bool,
}
/// Original link and digest identifying the installed materialization.
/// ```
/// use vibe_wt::ops_journal::PendingSubtreeSymlinkRecord;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingSubtreeSymlinkRecord {
    pub wt_root: PathBuf,
    pub rel_path: PathBuf,
    pub original_raw_target: PathBuf,
    pub was_dir_link: bool,
    pub staged_path: Option<PathBuf>,
    pub installed_digest: String,
    pub rollback_done: bool,
}
/// Complete forward intent, separate from the history undo cursor.
/// ```
/// use vibe_wt::ops_journal::PendingSubtreeOpMarker;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingSubtreeOpMarker {
    pub op_id: String,
    pub idempotency_key: String,
    pub kind: SubtreeUndoRecoveryKind,
    pub backup_refs: Vec<String>,
    pub before_family: Option<crate::family::FamilyDocument>,
    pub expected_after_family: Option<crate::family::FamilyDocument>,
    pub family_rollback_done: bool,
    pub refs: Vec<PendingSubtreeRefRecord>,
    pub worktrees: Vec<PendingSubtreeWorktreeRecord>,
    pub symlinks: Vec<PendingSubtreeSymlinkRecord>,
    pub unresolved_reason: Option<String>,
}
/// Read pending forward recovery without acquiring or creating a lock.
/// ```
/// let _ = vibe_wt::ops_journal::read_pending_subtree_op_readonly;
/// ```
pub fn read_pending_subtree_op_readonly(common: &Path) -> WtResult<Option<PendingSubtreeOpMarker>> {
    branch_payload::read(common, "subtree-op")
}
pub(crate) fn write_pending_subtree_op(common: &Path, m: &PendingSubtreeOpMarker) -> WtResult<()> {
    if read_pending_subtree_op_readonly(common)?.is_some_and(|old| old.op_id != m.op_id) {
        return Err(invalid("different subtree operation owns recovery marker"));
    }
    branch_payload::write(common, "subtree-op", m)
}
pub(crate) fn clear_pending_subtree_op_for(common: &Path, op_id: &str) -> WtResult<()> {
    if read_pending_subtree_op_readonly(common)?.is_some_and(|old| old.op_id != op_id) {
        return Err(invalid("different subtree operation owns recovery marker"));
    }
    branch_payload::clear(common, "subtree-op")
}

#[derive(Deserialize)]
pub(crate) struct PendingSubtreeOwnGcGuard {
    pub op_id: String,
    pub idempotency_key: String,
    pub backup_refs: Vec<String>,
}
pub(crate) fn read_pending_subtree_own_gc_guard_readonly(
    common: &Path,
) -> WtResult<Option<PendingSubtreeOwnGcGuard>> {
    branch_payload::read(common, "subtree-own-session")
}
pub(crate) fn read_own_session(
    common: &Path,
) -> WtResult<Option<crate::ops_subtree::own_session::SubtreeOwnSession>> {
    branch_payload::read(common, "subtree-own-session")
}
pub(crate) fn write_own_session(
    common: &Path,
    session: &crate::ops_subtree::own_session::SubtreeOwnSession,
) -> WtResult<()> {
    branch_payload::write(common, "subtree-own-session", session)
}
pub(crate) fn clear_own_session(common: &Path) -> WtResult<()> {
    branch_payload::clear(common, "subtree-own-session")
}

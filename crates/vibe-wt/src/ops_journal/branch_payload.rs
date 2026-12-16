//! Durable operation-bound branch and checkout recovery records.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::family::{
    BranchEdgeSnapshot, BranchRecord, ForkConfidence, HeadCursor, PlaceAttachment,
};
use crate::ops_inspect::quote_arg_str as quote;

impl Serialize for JournalVerb {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use JournalVerb::*;
        s.serialize_str(match self {
            Squash => "squash",
            Rebase => "rebase",
            Advance => "advance",
            Swap => "swap",
            Remove => "remove",
            Merge => "merge",
            Publish => "publish",
            Relocate => "relocate",
            BranchCreate => "branch_create",
            BranchRename => "branch_rename",
            BranchDelete => "branch_delete",
            BranchSetTarget => "branch_set_target",
            BranchAdopt => "branch_adopt",
            SwitchInPlace => "switch_in_place",
            SubtreeCopy => "subtree_copy",
            SubtreeMove => "subtree_move",
            Commit => "commit",
            Amend => "amend",
            Rollback => "rollback",
            TagCreate => "tag_create",
            CherryPick => "cherry_pick",
            Revert => "revert",
            Pull => "pull",
            Reset => "reset",
            StashDrop => "stash_drop",
            TagDelete => "tag_delete",
            Other(s) => s,
        })
    }
}
impl<'de> Deserialize<'de> for JournalVerb {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use JournalVerb::*;
        let s = String::deserialize(d)?;
        Ok(match s.as_str() {
            "squash" => Squash,
            "rebase" => Rebase,
            "advance" => Advance,
            "swap" => Swap,
            "remove" => Remove,
            "merge" => Merge,
            "publish" => Publish,
            "move" | "relocate" => Relocate,
            "branch_create" => BranchCreate,
            "branch_rename" => BranchRename,
            "branch_delete" => BranchDelete,
            "branch_set_target" => BranchSetTarget,
            "branch_adopt" => BranchAdopt,
            "switch_in_place" => SwitchInPlace,
            "subtree_copy" => SubtreeCopy,
            "subtree_move" => SubtreeMove,
            "commit" => Commit,
            "amend" => Amend,
            "rollback" => Rollback,
            "tag_create" => TagCreate,
            "cherry_pick" => CherryPick,
            "revert" => Revert,
            "pull" => Pull,
            "reset" => Reset,
            "stash_drop" => StashDrop,
            "tag_delete" => TagDelete,
            _ if !s.is_empty()
                && s.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_') =>
            {
                Other(s)
            }
            _ => return Err(serde::de::Error::custom("invalid operation verb")),
        })
    }
}
/// Historical inverse data; rollback snapshots live in the pending marker.
/// ```
/// use vibe_wt::ops_journal::branch_payload::BranchUndoPayload;
/// ```
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum BranchUndoPayload {
    Create {
        branch: String,
        created_oid: String,
    },
    Rename {
        old_branch: String,
        new_branch: String,
        tip_oid: String,
        before_record: BranchRecord,
        prior_child_edges: Vec<BranchEdgeSnapshot>,
        attached_place_id: Option<String>,
    },
    Delete {
        branch: String,
        tip_oid: String,
        backup_ref: String,
        before_record: Option<BranchRecord>,
        prior_child_edges: Vec<BranchEdgeSnapshot>,
    },
    Metadata {
        branch_full_ref: String,
        before_record: BranchRecord,
        after_record: BranchRecord,
    },
    SwitchInPlace {
        place_id: String,
        worktree_path: PathBuf,
        old_branch: Option<String>,
        old_detached_oid: Option<String>,
        before_old_record: Option<BranchRecord>,
        new_branch: String,
        new_head_oid: String,
        branch_created: bool,
        before_new_record: Option<BranchRecord>,
        shelved_old_shelf_id: Option<String>,
        restored_target_shelf_id: Option<String>,
    },
}
/// Whether the pending checkout is a forward action or its inverse.
/// ```
/// use vibe_wt::ops_journal::branch_payload::PendingInPlaceKind;
/// ```
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum PendingInPlaceKind {
    Forward,
    Undo,
}
/// Durable recovery phase, including compensation.
/// ```
/// use vibe_wt::ops_journal::branch_payload::PendingInPlacePhase;
/// ```
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum PendingInPlacePhase {
    ShelvingSource,
    SwitchingCheckout,
    UnshelvingTarget,
    DeletingCreatedBranch,
    PublishingMetadata,
    CompensatingCheckout,
    CompensatingRestoreSource,
    CompensatingPublishRollback,
}
/// A pinned checkout target.
/// ```
/// use vibe_wt::ops_journal::branch_payload::PendingCheckoutTarget;
/// ```
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum PendingCheckoutTarget {
    Branch {
        name: String,
        target_oid: String,
        create: bool,
        created_parent_ref: Option<String>,
    },
    Detached {
        oid: String,
    },
}
impl PendingCheckoutTarget {
    /// Short attached branch, if any.
    /// ```
    /// use vibe_wt::ops_journal::branch_payload::PendingCheckoutTarget;
    /// assert!(PendingCheckoutTarget::Detached { oid: "a".repeat(40) }.branch_name().is_none());
    /// ```
    pub fn branch_name(&self) -> Option<&str> {
        match self {
            Self::Branch { name, .. } => Some(name),
            _ => None,
        }
    }
    /// Frozen commit identity.
    /// ```
    /// use vibe_wt::ops_journal::branch_payload::PendingCheckoutTarget;
    /// assert_eq!(PendingCheckoutTarget::Detached { oid: "a".into() }.target_oid(), "a");
    /// ```
    pub fn target_oid(&self) -> &str {
        match self {
            Self::Branch { target_oid, .. } => target_oid,
            Self::Detached { oid } => oid,
        }
    }
    pub(crate) fn created_branch_full_ref(&self) -> Option<String> {
        match self {
            Self::Branch {
                name, create: true, ..
            } => Some(crate::family::local_branch_ref(name)),
            _ => None,
        }
    }
}
/// Distinguishes unfinished capture from a proven clean source.
/// ```
/// use vibe_wt::ops_journal::branch_payload::SourceShelfOutcome;
/// ```
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum SourceShelfOutcome {
    Pending,
    CleanNone,
    Captured(String),
}
/// Write-ahead record across Git, shelves, family metadata and history.
/// ```
/// use vibe_wt::ops_journal::branch_payload::PendingInPlaceMarker;
/// ```
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct PendingInPlaceMarker {
    pub op_id: String,
    pub idempotency_key: String,
    pub kind: PendingInPlaceKind,
    pub phase: PendingInPlacePhase,
    pub place_id: String,
    pub worktree_path: PathBuf,
    pub from_dest: PendingCheckoutTarget,
    pub to_dest: PendingCheckoutTarget,
    pub rollback_place_attachment: PlaceAttachment,
    pub rollback_place_head_cursor: Option<HeadCursor>,
    pub rollback_from_branch_record: Option<BranchRecord>,
    pub rollback_to_branch_record: Option<BranchRecord>,
    pub historical_before_old_record: Option<BranchRecord>,
    pub historical_before_new_record: Option<BranchRecord>,
    pub planned_source_shelf_id: String,
    pub source_shelf_outcome: SourceShelfOutcome,
    pub target_shelf_to_restore: Option<String>,
    pub target_shelf_applied: bool,
    pub delete_created_branch_on_undo: Option<(String, String)>,
    pub backup_ref: Option<String>,
    pub rollback_reason: Option<String>,
}
impl PendingInPlaceMarker {
    /// Command selecting exactly this recovery.
    /// ```
    /// let _ = vibe_wt::ops_journal::branch_payload::PendingInPlaceMarker::recovery_command;
    /// ```
    pub fn recovery_command(&self) -> String {
        if self.kind == PendingInPlaceKind::Undo {
            return format!("vwt undo {}", quote(&self.op_id));
        }
        let create = matches!(
            self.to_dest,
            PendingCheckoutTarget::Branch { create: true, .. }
        );
        format!(
            "vwt switch {}{} --in {}",
            if create { "-c " } else { "" },
            quote(self.to_dest.branch_name().unwrap_or("HEAD")),
            quote(&format!("path:{}", self.worktree_path.display()))
        )
    }
    pub(crate) fn captured_source_shelf_id(&self) -> Option<String> {
        match &self.source_shelf_outcome {
            SourceShelfOutcome::Captured(s) => Some(s.clone()),
            _ => None,
        }
    }
}
/// Forward intent persisted before changing a branch ref or lineage.
/// ```
/// use vibe_wt::ops_journal::branch_payload::PendingBranchOpAction;
/// ```
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum PendingBranchOpAction {
    Create {
        name: String,
        base_oid: String,
        logical_parent: Option<String>,
        merge_target: Option<String>,
    },
    Rename {
        old_name: String,
        new_name: String,
        tip_oid: String,
        before_record: BranchRecord,
        prior_child_edges: Vec<BranchEdgeSnapshot>,
        attached_place_id: Option<String>,
        checked_out_path: Option<PathBuf>,
    },
    Delete {
        name: String,
        tip_oid: String,
        backup_ref: String,
        force_delete: bool,
        before_record: Option<BranchRecord>,
        prior_child_edges: Vec<BranchEdgeSnapshot>,
        preserved_shelf_id: Option<String>,
    },
    SetTarget {
        branch_key: String,
        target_key: String,
        also_parent: bool,
        before_record: BranchRecord,
    },
    Adopt {
        branch_key: String,
        parent_key: String,
        also_target: bool,
        new_frontier: Option<(Vec<String>, ForkConfidence)>,
        before_record: BranchRecord,
    },
}
/// Operation identity survives failed metadata publication.
/// ```
/// use vibe_wt::ops_journal::branch_payload::PendingBranchOpMarker;
/// ```
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct PendingBranchOpMarker {
    pub op_id: String,
    pub idempotency_key: String,
    pub action: PendingBranchOpAction,
}
impl PendingBranchOpMarker {
    /// Quoted recovery command.
    /// ```
    /// let _ = vibe_wt::ops_journal::branch_payload::PendingBranchOpMarker::recovery_command;
    /// ```
    pub fn recovery_command(&self) -> String {
        use PendingBranchOpAction::*;
        let short = crate::family::display_branch_name;
        let args = match &self.action {
            Create { name, .. } => format!("create {}", quote(name)),
            Rename {
                old_name, new_name, ..
            } => format!("rename {} {}", quote(old_name), quote(new_name)),
            Delete {
                name, force_delete, ..
            } => format!(
                "delete {}{}",
                if *force_delete { "-D " } else { "" },
                quote(name)
            ),
            SetTarget {
                branch_key,
                target_key,
                also_parent,
                ..
            } => format!(
                "set-target {} {}{}",
                quote(short(branch_key)),
                quote(target_key),
                if *also_parent { " --also-parent" } else { "" }
            ),
            Adopt {
                branch_key,
                parent_key,
                also_target,
                ..
            } => format!(
                "adopt {} {}{}",
                quote(short(branch_key)),
                quote(parent_key),
                if *also_target { " --also-target" } else { "" }
            ),
        };
        format!("vwt branch {args}")
    }
}
pub(super) fn read<T: serde::de::DeserializeOwned>(c: &Path, name: &str) -> WtResult<Option<T>> {
    read_optional(c, &format!("vwt/journal/{name}.json"), 1024 * 1024)?
        .map(|b| serde_json::from_slice(&b).map_err(invalid))
        .transpose()
}
pub(super) fn write(c: &Path, name: &str, value: &impl Serialize) -> WtResult<()> {
    journal::dir(&c.join("vwt"))?;
    journal::dir(&c.join("vwt/journal"))?;
    journal::json(&c.join(format!("vwt/journal/{name}.json")), value)
}
pub(super) fn clear(c: &Path, name: &str) -> WtResult<()> {
    let p = c.join(format!("vwt/journal/{name}.json"));
    match fs::remove_file(&p) {
        Ok(()) => journal::sync_dir(&c.join("vwt/journal")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(WtError::io(p, e)),
    }
}
/// Read without creating directories or locks.
/// ```
/// let _ = vibe_wt::ops_journal::branch_payload::read_pending_in_place_readonly;
/// ```
pub fn read_pending_in_place_readonly(c: &Path) -> WtResult<Option<PendingInPlaceMarker>> {
    read(c, "in-place-switch")
}
/// Durably replace the current checkout recovery record.
/// ```
/// let _ = vibe_wt::ops_journal::branch_payload::write_pending_in_place;
/// ```
pub fn write_pending_in_place(c: &Path, m: &PendingInPlaceMarker) -> WtResult<()> {
    write(c, "in-place-switch", m)
}
/// Remove a completed recovery record.
/// ```
/// let _ = vibe_wt::ops_journal::branch_payload::clear_pending_in_place;
/// ```
pub fn clear_pending_in_place(c: &Path) -> WtResult<()> {
    clear(c, "in-place-switch")
}
/// Read a forward branch intent without writes.
/// ```
/// let _ = vibe_wt::ops_journal::branch_payload::read_pending_branch_op_readonly;
/// ```
pub fn read_pending_branch_op_readonly(c: &Path) -> WtResult<Option<PendingBranchOpMarker>> {
    read(c, "branch-op")
}
/// Publish a branch intent before mutation.
/// ```
/// let _ = vibe_wt::ops_journal::branch_payload::write_pending_branch_op;
/// ```
pub fn write_pending_branch_op(c: &Path, m: &PendingBranchOpMarker) -> WtResult<()> {
    write(c, "branch-op", m)
}
/// Clear a completed branch intent.
/// ```
/// let _ = vibe_wt::ops_journal::branch_payload::clear_pending_branch_op;
/// ```
pub fn clear_pending_branch_op(c: &Path) -> WtResult<()> {
    clear(c, "branch-op")
}
/// Admission identity, independent of Git observations.
/// ```
/// use vibe_wt::ops_journal::branch_payload::PendingCaller;
/// ```
#[derive(Clone, Copy)]
pub enum PendingCaller<'a> {
    BranchCreate {
        name: &'a str,
    },
    BranchRename {
        old_name: &'a str,
        new_name: &'a str,
    },
    BranchDelete {
        name: &'a str,
    },
    BranchSetTarget {
        branch_key: &'a str,
        target_key: &'a str,
    },
    BranchAdopt {
        branch_key: &'a str,
        parent_key: &'a str,
    },
    SwitchInPlace {
        place_path: &'a Path,
        target_branch: &'a str,
    },
}
/// Only matching recovery can pass a pending marker.
/// ```
/// use vibe_wt::ops_journal::branch_payload::PendingAdmission;
/// ```
pub enum PendingAdmission {
    Fresh,
    ResumeBranchOp(Box<PendingBranchOpMarker>),
    ResumeSwitchInPlace(Box<PendingInPlaceMarker>),
}
pub(crate) fn gate(c: &Path, name: &str, reason: impl Into<String>) -> WtError {
    WtError::SafetyGate {
        gate: name.into(),
        path: c.into(),
        reason: reason.into(),
    }
}
/// Must be repeated under the journal lock immediately before mutation.
/// ```
/// let _ = vibe_wt::ops_journal::branch_payload::check_pending_admission_readonly;
/// ```
pub fn check_pending_admission_readonly(
    c: &Path,
    caller: PendingCaller<'_>,
) -> WtResult<PendingAdmission> {
    let b = read_pending_branch_op_readonly(c)?;
    let m = read_pending_in_place_readonly(c)?;
    if read_pending_promote_readonly(c)?.is_some()
        || read_pending_subtree_undo_readonly(c)?.is_some()
        || writers::read_pending_merge_undo_readonly(c)?.is_some()
    {
        return Err(gate(
            c,
            "pending-recovery-operation",
            "finish the pending recovery first",
        ));
    }
    if b.is_some() && m.is_some() {
        return Err(gate(
            c,
            "multiple-pending-recovery-markers",
            "multiple pending recovery markers exist",
        ));
    }
    if let Some(b) = b {
        use PendingBranchOpAction as A;
        use PendingCaller as C;
        let same = |a: &str, b: &str| a == b || crate::family::display_branch_name(a) == b;
        let matches = match (&b.action, caller) {
            (A::Create { name: a, .. }, C::BranchCreate { name: b })
            | (A::Delete { name: a, .. }, C::BranchDelete { name: b }) => a == b,
            (
                A::Rename {
                    old_name: a,
                    new_name: b,
                    ..
                },
                C::BranchRename {
                    old_name: x,
                    new_name: y,
                },
            ) => a == x && b == y,
            (
                A::SetTarget {
                    branch_key: a,
                    target_key: b,
                    ..
                },
                C::BranchSetTarget {
                    branch_key: x,
                    target_key: y,
                },
            )
            | (
                A::Adopt {
                    branch_key: a,
                    parent_key: b,
                    ..
                },
                C::BranchAdopt {
                    branch_key: x,
                    parent_key: y,
                },
            ) => same(a, x) && same(b, y),
            _ => false,
        };
        if matches {
            return Ok(PendingAdmission::ResumeBranchOp(Box::new(b)));
        }
        return Err(gate(
            c,
            "pending-branch-op",
            format!(
                "unfinished branch operation `{}` exists; re-run `{}` to finish recovery first",
                b.op_id,
                b.recovery_command()
            ),
        ));
    }
    if let Some(m) = m {
        if m.kind == PendingInPlaceKind::Forward
            && matches!(caller, PendingCaller::SwitchInPlace { place_path, target_branch } if m.worktree_path == place_path && m.to_dest.branch_name() == Some(target_branch))
        {
            return Ok(PendingAdmission::ResumeSwitchInPlace(Box::new(m)));
        }
        return Err(gate(
            c,
            "pending-in-place-switch",
            format!(
                "unfinished in-place switch `{}` exists; re-run `{}` to finish recovery first",
                m.op_id,
                m.recovery_command()
            ),
        ));
    }
    Ok(PendingAdmission::Fresh)
}

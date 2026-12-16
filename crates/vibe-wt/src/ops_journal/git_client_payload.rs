specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
/// Inverse data for selective commits, amendments and future rollback operations.
/// ```
/// let _: Option<vibe_wt::ops_journal::GitClientUndoPayload> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum GitClientUndoPayload {
    Commit {
        before_oid: Option<String>,
        after_oid: String,
        branch: Option<String>,
        worktree_path: PathBuf,
        backup_ref: Option<String>,
        amended: bool,
    },
    TagCreate {
        name: String,
        ref_name: String,
        target_oid: String,
        worktree_path: PathBuf,
    },
    TagDelete {
        name: String,
        ref_name: String,
        object_oid: String,
        backup_ref: String,
        worktree_path: PathBuf,
    },
    Rollback {
        rollback_id: String,
        worktree_path: PathBuf,
        paths: Vec<String>,
    },
}
fn validate_git_client(e: &JournalEntry) -> WtResult<()> {
    let agrees = matches!(
        (&e.verb, &e.git_client_payload),
        (
            JournalVerb::Commit,
            Some(GitClientUndoPayload::Commit { amended: false, .. })
        ) | (
            JournalVerb::Amend,
            Some(GitClientUndoPayload::Commit { amended: true, .. })
        ) | (
            JournalVerb::Rollback,
            Some(GitClientUndoPayload::Rollback { .. })
        ) | (
            JournalVerb::TagCreate,
            Some(GitClientUndoPayload::TagCreate { .. })
        ) | (
            JournalVerb::TagDelete,
            Some(GitClientUndoPayload::TagDelete { .. })
        )
    );
    if (e.git_client_payload.is_some()
        || matches!(
            e.verb,
            JournalVerb::Commit
                | JournalVerb::Amend
                | JournalVerb::Rollback
                | JournalVerb::TagCreate
                | JournalVerb::TagDelete
        ))
        && !agrees
    {
        return Err(invalid("git client verb/payload mismatch"));
    }
    Ok(())
}
pub(crate) fn record_git_client_journal(
    common: &Path,
    op_id: String,
    payload: GitClientUndoPayload,
    summary: impl Into<String>,
) -> WtResult<String> {
    let mut e = JournalEntry::new(
        match &payload {
            GitClientUndoPayload::TagCreate { .. } => JournalVerb::TagCreate,
            GitClientUndoPayload::TagDelete { .. } => JournalVerb::TagDelete,
            GitClientUndoPayload::Commit { amended: true, .. } => JournalVerb::Amend,
            GitClientUndoPayload::Commit { .. } => JournalVerb::Commit,
            GitClientUndoPayload::Rollback { .. } => JournalVerb::Rollback,
        },
        true,
        summary,
    );
    e.op_id = op_id;
    match &payload {
        GitClientUndoPayload::Commit {
            before_oid,
            after_oid,
            branch,
            worktree_path,
            backup_ref,
            ..
        } => {
            e.before_oid = before_oid.clone();
            e.after_oid = Some(after_oid.clone());
            e.branch = branch.clone();
            e.worktree_path = Some(worktree_path.clone());
            e.backup_refs.extend(backup_ref.clone());
        }
        GitClientUndoPayload::TagDelete {
            worktree_path,
            backup_ref,
            ..
        } => {
            e.worktree_path = Some(worktree_path.clone());
            e.backup_refs.push(backup_ref.clone());
        }
        GitClientUndoPayload::TagCreate { worktree_path, .. }
        | GitClientUndoPayload::Rollback { worktree_path, .. } => {
            e.worktree_path = Some(worktree_path.clone())
        }
    }
    e.git_client_payload = Some(payload);
    append_entry(common, &e)
}
pub(crate) fn retire_compensated_entry(common: &Path, op_id: &str) -> WtResult<bool> {
    let _guard = acquire_journal_lock(common)?;
    let mut entries = list_entries(common)?;
    let before = entries.len();
    entries.retain(|e| e.op_id != op_id);
    if before == entries.len() {
        return Ok(false);
    }
    persist(common, &entries)?;
    Ok(true)
}
impl JournalEntry {
    pub(super) fn semantic_payload_eq(&self, other: &Self) -> bool {
        self.git_client_payload == other.git_client_payload
            && self.branch_payload == other.branch_payload
            && self.subtree_payload == other.subtree_payload
            && self.group_id == other.group_id
            && self.merge_extra == other.merge_extra
            && self.verb == other.verb
            && self.undoable == other.undoable
            && self.worktree_path == other.worktree_path
            && self.branch == other.branch
            && self.before_oid == other.before_oid
            && self.after_oid == other.after_oid
            && self.target_branch == other.target_branch
            && self.target_before_oid == other.target_before_oid
            && self.target_after_oid == other.target_after_oid
            && self.target_worktree_path == other.target_worktree_path
            && self.swap_other_path == other.swap_other_path
            && self.swap_other_branch == other.swap_other_branch
            && self.swap_other_oid == other.swap_other_oid
            && self.backup_refs == other.backup_refs
            && self.removed_nodes == other.removed_nodes
    }
}
pub(super) fn validate(e: &JournalEntry) -> WtResult<()> {
    if e.schema != JOURNAL_SCHEMA_VERSION
        || e.op_id.trim().is_empty()
        || matches!(&e.verb, JournalVerb::Other(v) if v.is_empty())
    {
        return Err(invalid("unsupported schema or missing operation ID"));
    }
    validate_git_client(e)?;
    Ok(())
}
pub(super) fn persist(common: &Path, entries: &[JournalEntry]) -> WtResult<()> {
    let mut buf = Vec::new();
    for e in entries {
        serde_json::to_writer(&mut buf, e).map_err(invalid)?;
        buf.push(b'\n');
    }
    journal::save(&common.join(HISTORY), &buf)
}

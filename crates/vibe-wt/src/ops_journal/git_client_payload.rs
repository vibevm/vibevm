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
    /// Durable cherry_pick recovery data.
    CherryPick {
        before_oid: String,
        after_oid: String,
        branch: Option<String>,
        worktree_path: PathBuf,
        backup_ref: String,
    },
    /// Durable revert recovery data.
    Revert {
        before_oid: String,
        after_oid: String,
        branch: Option<String>,
        worktree_path: PathBuf,
        backup_ref: String,
    },
    /// Local pull endpoints and the observed upstream.
    Pull {
        before_oid: String,
        after_oid: String,
        branch: Option<String>,
        worktree_path: PathBuf,
        backup_ref: String,
        strategy: String,
        remote_ref: String,
    },
    /// Durable reset recovery data.
    Reset {
        before_oid: String,
        after_oid: String,
        branch: Option<String>,
        worktree_path: PathBuf,
        backup_ref: String,
        mode: String,
        shelf_id: Option<String>,
        prior_index_tree: Option<String>,
    },
    /// Durable stash_drop recovery data.
    StashDrop {
        oid: String,
        message: String,
        backup_ref: String,
        worktree_path: PathBuf,
    },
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
            JournalVerb::CherryPick,
            Some(GitClientUndoPayload::CherryPick { .. })
        ) | (
            JournalVerb::Revert,
            Some(GitClientUndoPayload::Revert { .. })
        ) | (JournalVerb::Pull, Some(GitClientUndoPayload::Pull { .. }))
            | (JournalVerb::Reset, Some(GitClientUndoPayload::Reset { .. }))
            | (
                JournalVerb::StashDrop,
                Some(GitClientUndoPayload::StashDrop { .. })
            )
            | (
                JournalVerb::Commit,
                Some(GitClientUndoPayload::Commit { amended: false, .. })
            )
            | (
                JournalVerb::Amend,
                Some(GitClientUndoPayload::Commit { amended: true, .. })
            )
            | (
                JournalVerb::Rollback,
                Some(GitClientUndoPayload::Rollback { .. })
            )
            | (
                JournalVerb::TagCreate,
                Some(GitClientUndoPayload::TagCreate { .. })
            )
            | (
                JournalVerb::TagDelete,
                Some(GitClientUndoPayload::TagDelete { .. })
            )
    );
    if (e.git_client_payload.is_some()
        || matches!(
            e.verb,
            JournalVerb::CherryPick
                | JournalVerb::Revert
                | JournalVerb::Pull
                | JournalVerb::Reset
                | JournalVerb::StashDrop
                | JournalVerb::Commit
                | JournalVerb::Amend
                | JournalVerb::Rollback
                | JournalVerb::TagCreate
                | JournalVerb::TagDelete
        ))
        && !agrees
    {
        return Err(invalid("git client verb/payload mismatch"));
    }
    use GitClientUndoPayload as P;
    if let Some(P::Reset {
        mode,
        shelf_id,
        prior_index_tree,
        ..
    }) = &e.git_client_payload
        && (!matches!(mode.as_str(), "soft" | "mixed" | "hard")
            || shelf_id.is_some() && mode != "hard"
            || prior_index_tree
                .as_deref()
                .is_some_and(|t| mode != "mixed" || !backup_refs::valid_oid(t)))
    {
        return Err(invalid("inconsistent reset recovery data"));
    }
    let (path, backup) = match &e.git_client_payload {
        Some(
            P::CherryPick {
                before_oid,
                after_oid,
                worktree_path,
                branch,
                backup_ref,
            }
            | P::Revert {
                before_oid,
                after_oid,
                worktree_path,
                branch,
                backup_ref,
            }
            | P::Pull {
                before_oid,
                after_oid,
                worktree_path,
                branch,
                backup_ref,
                ..
            }
            | P::Reset {
                before_oid,
                after_oid,
                worktree_path,
                branch,
                backup_ref,
                ..
            },
        ) => {
            if !backup_refs::valid_oid(before_oid)
                || !backup_refs::valid_oid(after_oid)
                || e.before_oid.as_ref() != Some(before_oid)
                || e.after_oid.as_ref() != Some(after_oid)
                || &e.branch != branch
            {
                return Err(invalid("inconsistent history endpoints"));
            }
            (worktree_path, backup_ref)
        }
        Some(P::StashDrop {
            worktree_path,
            backup_ref,
            oid,
            ..
        }) => {
            if !backup_refs::valid_oid(oid) {
                return Err(invalid("invalid stash object"));
            }
            (worktree_path, backup_ref)
        }
        _ => return Ok(()),
    };
    if !path.is_absolute()
        || e.worktree_path.as_ref() != Some(path)
        || !backup.starts_with("refs/vwt/backup/")
        || !e.backup_refs.contains(backup)
    {
        return Err(invalid("invalid history backup context"));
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
            GitClientUndoPayload::CherryPick { .. } => JournalVerb::CherryPick,
            GitClientUndoPayload::Revert { .. } => JournalVerb::Revert,
            GitClientUndoPayload::Pull { .. } => JournalVerb::Pull,
            GitClientUndoPayload::Reset { .. } => JournalVerb::Reset,
            GitClientUndoPayload::StashDrop { .. } => JournalVerb::StashDrop,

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
        GitClientUndoPayload::CherryPick {
            before_oid,
            after_oid,
            worktree_path,
            branch,
            backup_ref,
            ..
        }
        | GitClientUndoPayload::Revert {
            before_oid,
            after_oid,
            worktree_path,
            branch,
            backup_ref,
            ..
        }
        | GitClientUndoPayload::Pull {
            before_oid,
            after_oid,
            worktree_path,
            branch,
            backup_ref,
            ..
        }
        | GitClientUndoPayload::Reset {
            before_oid,
            after_oid,
            worktree_path,
            branch,
            backup_ref,
            ..
        } => {
            e.before_oid = Some(before_oid.clone());
            e.after_oid = Some(after_oid.clone());
            e.branch = branch.clone();
            e.worktree_path = Some(worktree_path.clone());
            e.backup_refs.push(backup_ref.clone());
        }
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
        GitClientUndoPayload::StashDrop {
            worktree_path,
            backup_ref,
            ..
        }
        | GitClientUndoPayload::TagDelete {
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

#[derive(Deserialize)]
pub(crate) struct PendingInteractiveRebaseGcGuard {
    pub op_id: String,
    pub backup_ref: String,
    #[serde(default)]
    pub worktree_path: Option<PathBuf>,
    #[serde(default)]
    pub shelf_id: Option<String>,
}
#[derive(Serialize, Deserialize, PartialEq, Eq, Clone, Copy)]
pub(crate) enum ResetUndoStage {
    Started,
    Restored,
    Stamped,
}
#[derive(Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct PendingResetUndoMarker {
    pub op_id: String,
    pub worktree_path: PathBuf,
    pub branch: Option<String>,
    pub before_oid: String,
    pub after_oid: String,
    pub mode: String,
    pub shelf_id: Option<String>,
    pub prior_index_tree: Option<String>,
    pub stage: ResetUndoStage,
}
pub(crate) fn read_session<T: serde::de::DeserializeOwned>(
    c: &Path,
    name: &str,
) -> WtResult<Option<T>> {
    read_optional(c, &format!("vwt/{name}.json"), 16 * 1024 * 1024)?
        .map(|b| serde_json::from_slice(&b).map_err(invalid))
        .transpose()
}
pub(crate) fn clear_session(c: &Path, name: &str) -> WtResult<()> {
    let p = c.join(format!("vwt/{name}.json"));
    fs::remove_file(&p).map_err(|e| WtError::io(&p, e))?;
    journal::sync_dir(&c.join("vwt"))
}
pub(crate) fn read_pending_interactive_rebase_gc_guard_readonly(
    c: &Path,
) -> WtResult<Option<PendingInteractiveRebaseGcGuard>> {
    read_session(c, "interactive-rebase-session")
}
pub(crate) fn read_pending_history_op_gc_guard_readonly(
    c: &Path,
) -> WtResult<Option<PendingInteractiveRebaseGcGuard>> {
    read_session(c, "pending-history-op")
}
pub(crate) fn read_pending_pull_op_gc_guard_readonly(
    c: &Path,
) -> WtResult<Option<PendingInteractiveRebaseGcGuard>> {
    read_session(c, "pending-pull-op")
}
pub(crate) fn read_reset_undo(c: &Path) -> WtResult<Option<PendingResetUndoMarker>> {
    read_session(c, "pending-reset-undo")
}
pub(super) fn history_guards(
    c: &Path,
    entries: &[JournalEntry],
) -> WtResult<Vec<PendingInteractiveRebaseGcGuard>> {
    let mut guards: Vec<_> = read_pending_interactive_rebase_gc_guard_readonly(c)?
        .into_iter()
        .chain(read_pending_history_op_gc_guard_readonly(c)?)
        .chain(read_pending_pull_op_gc_guard_readonly(c)?)
        .collect();
    if let Some(m) = read_reset_undo(c)? {
        // Reset always has a durable journal entry. Retaining it also retains all its backup refs.
        guards.push(PendingInteractiveRebaseGcGuard {
            op_id: m.op_id.clone(),
            backup_ref: entries
                .iter()
                .find(|e| e.op_id == m.op_id && e.verb == JournalVerb::Reset)
                .and_then(|e| e.backup_refs.first())
                .cloned()
                .ok_or_else(|| invalid("missing reset undo journal entry"))?,
            worktree_path: Some(m.worktree_path),
            shelf_id: m.shelf_id,
        });
    }
    Ok(guards)
}

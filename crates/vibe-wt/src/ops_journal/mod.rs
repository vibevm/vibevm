//! Atomic operation history. Acquire endpoint guards and exchange lease before this lock.
#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
);
pub mod backup_refs;
pub mod branch_payload;
mod subtree_payload;
pub use subtree_payload::*;
pub(crate) use writers::read_pending_promote_readonly;
pub use writers::record_subtree_journal;
pub(crate) mod writers;
use crate::{
    RepoContext, WtError, WtResult, git::audit::without_preview_writes, ops_promote::journal,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs::{self, File, OpenOptions},
    io::{self, Read},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
/// JSONL format version.
pub const JOURNAL_SCHEMA_VERSION: u32 = 1;
/// Thirty days unless overridden in user configuration.
pub const DEFAULT_UNDO_HISTORY_SECS: u64 = 30 * 86400;
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
/// ```
/// use vibe_wt::ops_journal::DeletedBranchUndo;
/// ```
pub struct DeletedBranchUndo {
    pub branch: String,
    pub tip_oid: String,
    pub backup_ref: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
/// ```
/// use vibe_wt::ops_journal::CarriedFileUndo;
/// ```
pub struct CarriedFileUndo {
    pub rel_path: String,
    pub existed_before: bool,
    pub backup_rel: Option<String>,
    pub target_after_sha256: String,
}
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
/// ```
/// use vibe_wt::ops_journal::MergeUndoExtra;
/// ```
pub struct MergeUndoExtra {
    pub extra_deleted_branches: Vec<DeletedBranchUndo>,
    pub switched_to_branch: Option<String>,
    pub carry_backup_id: Option<String>,
    pub carried_files: Vec<CarriedFileUndo>,
    pub deferred_source_only: bool,
}
#[derive(Debug, Clone, PartialEq, Eq)]
/// ```
/// use vibe_wt::ops_journal::JournalVerb;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub enum JournalVerb {
    Squash,
    Rebase,
    Advance,
    Swap,
    Remove,
    Merge,
    Publish,
    Relocate,
    BranchCreate,
    BranchRename,
    BranchDelete,
    BranchSetTarget,
    BranchAdopt,
    SwitchInPlace,
    SubtreeCopy,
    SubtreeMove,
    Other(String),
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
/// ```
/// use vibe_wt::ops_journal::RemovedNodeRecord;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct RemovedNodeRecord {
    #[serde(default)]
    pub node_id: Option<String>,
    #[serde(default)]
    pub parent_id: Option<String>,
    #[serde(default)]
    pub reparented_children: Vec<(String, Option<String>)>,
    pub worktree_path: PathBuf,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub head_oid: Option<String>,
    #[serde(default)]
    pub branch_deleted: bool,
    #[serde(default)]
    pub backup_ref: Option<String>,
    #[serde(default)]
    pub reclaimed_slot: Option<u32>,
    #[serde(default)]
    pub trash_id: Option<String>,
    #[serde(default)]
    pub purged_immediately: bool,
    #[serde(default)]
    pub preserved_outside_git: Vec<String>,
    #[serde(default)]
    pub retain_until_epoch_secs: Option<u64>,
    #[serde(default)]
    pub created_from_oid: Option<String>,
    #[serde(default)]
    pub transfer_mode: Option<crate::family::TransferMode>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
/// ```
/// use vibe_wt::ops_journal::JournalEntry;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct JournalEntry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge_extra: Option<MergeUndoExtra>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch_payload: Option<branch_payload::BranchUndoPayload>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtree_payload: Option<SubtreeUndoPayload>,
    pub schema: u32,
    pub op_id: String,
    #[serde(default)]
    pub idempotency_key: Option<String>,
    pub verb: JournalVerb,
    pub undoable: bool,
    #[serde(default)]
    pub non_undoable_reason: Option<String>,
    pub created_at_ms: u64,
    #[serde(default)]
    pub undone_at_ms: Option<u64>,
    pub summary: String,
    #[serde(default)]
    pub worktree_path: Option<PathBuf>,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub before_oid: Option<String>,
    #[serde(default)]
    pub after_oid: Option<String>,
    #[serde(default)]
    pub target_branch: Option<String>,
    #[serde(default)]
    pub target_before_oid: Option<String>,
    #[serde(default)]
    pub target_after_oid: Option<String>,
    #[serde(default)]
    pub target_worktree_path: Option<PathBuf>,
    #[serde(default)]
    pub swap_other_path: Option<PathBuf>,
    #[serde(default)]
    pub swap_other_branch: Option<String>,
    #[serde(default)]
    pub swap_other_oid: Option<String>,
    #[serde(default)]
    pub backup_refs: Vec<String>,
    #[serde(default)]
    pub removed_nodes: Vec<RemovedNodeRecord>,
}
impl JournalEntry {
    /// ```
    /// let _ = vibe_wt::ops_journal::JournalEntry::new(vibe_wt::ops_journal::JournalVerb::Swap,true,"swap");
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
    )]
    pub fn new(verb: JournalVerb, undoable: bool, summary: impl Into<String>) -> Self {
        Self {
            group_id: None,
            merge_extra: None,
            branch_payload: None,
            subtree_payload: None,
            schema: JOURNAL_SCHEMA_VERSION,
            op_id: next_op_id(),
            verb,
            undoable,
            summary: summary.into(),
            created_at_ms: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64,
            idempotency_key: Default::default(),
            non_undoable_reason: Default::default(),
            undone_at_ms: Default::default(),
            worktree_path: Default::default(),
            branch: Default::default(),
            before_oid: Default::default(),
            after_oid: Default::default(),
            target_branch: Default::default(),
            target_before_oid: Default::default(),
            target_after_oid: Default::default(),
            target_worktree_path: Default::default(),
            swap_other_path: Default::default(),
            swap_other_branch: Default::default(),
            swap_other_oid: Default::default(),
            backup_refs: Default::default(),
            removed_nodes: Default::default(),
        }
    }
    fn semantic_payload_eq(&self, other: &Self) -> bool {
        self.branch_payload == other.branch_payload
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
/// ```
/// use vibe_wt::ops_journal::next_op_id;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn next_op_id() -> String {
    backup_refs::unique_leaf()
}
fn invalid(reason: impl ToString) -> WtError {
    WtError::InvalidInput {
        field: "ops-journal".into(),
        reason: reason.to_string(),
    }
}
fn validate(e: &JournalEntry) -> WtResult<()> {
    if e.schema != JOURNAL_SCHEMA_VERSION
        || e.op_id.trim().is_empty()
        || matches!(&e.verb, JournalVerb::Other(v) if v.is_empty())
    {
        return Err(invalid("unsupported schema or missing operation ID"));
    }
    Ok(())
}
fn metadata(p: &Path) -> WtResult<Option<fs::Metadata>> {
    match fs::symlink_metadata(p) {
        Ok(m) => Ok(Some(m)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(WtError::io(p, e)),
    }
}
fn open(p: &Path, create: bool) -> WtResult<File> {
    let mut opts = OpenOptions::new();
    opts.read(true).create(create).write(create);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let f = opts.open(p).map_err(|e| WtError::io(p, e))?;
    if !f.metadata().map_err(|e| WtError::io(p, e))?.is_file() {
        return Err(invalid("expected regular file"));
    }
    Ok(f)
}
#[allow(dead_code)]
/// ```
/// use vibe_wt::ops_journal::JournalLockGuard;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct JournalLockGuard(File);
fn lock_file(common: &Path) -> WtResult<File> {
    let dir = common.join("vwt");
    journal::dir(&dir)?;
    let p = dir.join("ops-journal.lock");
    if metadata(&p)?.is_some_and(|m| !m.is_file() || vibe_reflink::is_symlink_or_junction(&m)) {
        return Err(invalid("invalid journal lock"));
    }
    open(&p, true)
}
pub(crate) fn acquire_journal_lock(common: &Path) -> WtResult<JournalLockGuard> {
    let f = lock_file(common)?;
    f.lock().map_err(|e| WtError::io(common, e))?;
    Ok(JournalLockGuard(f))
}
#[allow(dead_code)]
pub(crate) fn try_acquire_journal_lock_nonblocking(
    common: &Path,
) -> WtResult<Option<JournalLockGuard>> {
    let f = lock_file(common)?;
    match f.try_lock() {
        Ok(()) => Ok(Some(JournalLockGuard(f))),
        Err(fs::TryLockError::WouldBlock) => Ok(None),
        Err(fs::TryLockError::Error(e)) => Err(WtError::io(common, e)),
    }
}
const HISTORY: &str = "vwt/ops-journal.jsonl";
pub(crate) fn read_optional(common: &Path, rel: &str, limit: u64) -> WtResult<Option<Vec<u8>>> {
    let mut p = common.to_owned();
    let mut parts = rel.split('/').peekable();
    while let Some(part) = parts.next() {
        p.push(part);
        let Some(m) = metadata(&p)? else {
            return Ok(None);
        };
        if vibe_reflink::is_symlink_or_junction(&m)
            || if parts.peek().is_some() {
                !m.is_dir()
            } else {
                !m.is_file() || m.len() > limit
            }
        {
            return Err(invalid(format!("invalid journal path {}", p.display())));
        }
    }
    let mut bytes = Vec::new();
    open(&p, false)?
        .take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|e| WtError::io(&p, e))?;
    if bytes.len() as u64 > limit {
        return Err(invalid("oversized journal"));
    }
    Ok(Some(bytes))
}
/// ```
/// use vibe_wt::ops_journal::list_entries;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn list_entries(common: &Path) -> WtResult<Vec<JournalEntry>> {
    without_preview_writes(|| {
        let bytes = read_optional(common, HISTORY, u64::MAX)?.unwrap_or_default();
        let mut ids = BTreeSet::new();
        let mut rows = Vec::new();
        for line in bytes.split_inclusive(|&b| b == b'\n') {
            let line = line
                .strip_suffix(b"\n")
                .ok_or_else(|| invalid("truncated journal"))?;
            if line.is_empty() {
                continue;
            }
            let e: JournalEntry = serde_json::from_slice(line).map_err(invalid)?;
            validate(&e)?;
            if !ids.insert(e.op_id.clone()) {
                return Err(invalid("duplicate operation ID"));
            }
            rows.push(e);
        }
        Ok(rows)
    })
}
fn persist(common: &Path, entries: &[JournalEntry]) -> WtResult<()> {
    let mut buf = Vec::new();
    for e in entries {
        serde_json::to_writer(&mut buf, e).map_err(invalid)?;
        buf.push(b'\n');
    }
    journal::save(&common.join(HISTORY), &buf)
}
/// ```
/// use vibe_wt::ops_journal::append_entry;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn append_entry(common: &Path, entry: &JournalEntry) -> WtResult<String> {
    validate(entry)?;
    append_entry_locked(common, &acquire_journal_lock(common)?, entry)
}
pub(crate) fn append_entry_locked(
    common: &Path,
    _guard: &JournalLockGuard,
    entry: &JournalEntry,
) -> WtResult<String> {
    validate(entry)?;
    let mut entries = list_entries(common)?;
    if let Some(key) = entry.idempotency_key.as_deref()
        && let Some(existing) = entries
            .iter()
            .find(|e| e.idempotency_key.as_deref() == Some(key))
    {
        if existing.semantic_payload_eq(entry) {
            return Ok(existing.op_id.clone());
        }
        return Err(invalid(format!(
            "conflicting payload for existing idempotency_key `{key}`"
        )));
    }
    if entries.iter().any(|e| e.op_id == entry.op_id) {
        return Err(invalid("duplicate operation ID"));
    }
    entries.push(entry.clone());
    persist(common, &entries)?;
    Ok(entry.op_id.clone())
}
/// ```
/// use vibe_wt::ops_journal::mark_entry_undone;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn mark_entry_undone(common: &Path, op_id: &str, undone_at_ms: u64) -> WtResult<()> {
    let _guard = acquire_journal_lock(common)?;
    mark_entry_undone_locked(common, &_guard, op_id, undone_at_ms)
}
pub(crate) fn mark_entry_undone_locked(
    common: &Path,
    _guard: &JournalLockGuard,
    op_id: &str,
    undone_at_ms: u64,
) -> WtResult<()> {
    let mut entries = list_entries(common)?;
    let e = entries
        .iter_mut()
        .find(|e| e.op_id == op_id)
        .ok_or_else(|| invalid("unknown operation"))?;
    if e.undone_at_ms.is_none() {
        e.undone_at_ms = Some(undone_at_ms);
        persist(common, &entries)?;
    }
    Ok(())
}
#[derive(Debug, Default)]
/// ```
/// use vibe_wt::ops_journal::HistoryGcReport;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct HistoryGcReport {
    pub expired_backup_refs: Vec<String>,
    pub expired_journal_entries: usize,
    pub preserved_unknown_age_refs: usize,
    pub protected_active_refs: usize,
    pub failed_backup_refs: Vec<String>,
}
/// ```
/// use vibe_wt::ops_journal::gc_expired_history;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn gc_expired_history(
    repo: &RepoContext,
    history_secs: u64,
    dry_run: bool,
) -> WtResult<HistoryGcReport> {
    gc_expired_history_with_hook(repo, history_secs, dry_run, || {})
}
pub(super) fn gc_expired_history_with_hook(
    repo: &RepoContext,
    history_secs: u64,
    dry_run: bool,
    after_list_refs: impl FnOnce(),
) -> WtResult<HistoryGcReport> {
    let common = &repo.git_common_dir;
    let run = || {
        let refs = backup_refs::list_all_backup_refs(repo)?;
        after_list_refs();
        let mut entries = list_entries(common)?;
        let pending = read_pending_promote_readonly(common)?;
        let in_place = branch_payload::read_pending_in_place_readonly(common)?;
        let branch_op = branch_payload::read_pending_branch_op_readonly(common)?;
        let merge = writers::read_pending_merge_undo_readonly(common)?;
        let subtree = read_pending_subtree_undo_readonly(common)?;
        let subtree_op = read_pending_subtree_op_readonly(common)?;
        let own = read_pending_subtree_own_gc_guard_readonly(common)?;
        let floor = writers::floor(common, dry_run)?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(invalid)?
            .as_secs();
        let expired = |ts| history_secs == 0 || now.saturating_sub(ts) > history_secs;
        let mut report = HistoryGcReport::default();
        let total = entries.len();
        entries.retain(|e| {
            in_place.as_ref().is_some_and(|m| {
                e.op_id == m.op_id || e.idempotency_key.as_ref() == Some(&m.idempotency_key)
            }) || branch_op.as_ref().is_some_and(|m| {
                e.op_id == m.op_id || e.idempotency_key.as_ref() == Some(&m.idempotency_key)
            }) || pending.as_ref().is_some_and(|p| {
                e.idempotency_key.as_ref() == Some(&p.idempotency_key)
                    || p.undo_of_op_id.as_ref() == Some(&e.op_id)
            }) || merge.as_ref() == Some(&e.op_id)
                || subtree.as_ref().is_some_and(|m| m.op_id == e.op_id)
                || subtree_op.as_ref().is_some_and(|m| {
                    e.op_id == m.op_id || e.idempotency_key.as_ref() == Some(&m.idempotency_key)
                })
                || own.as_ref().is_some_and(|m| {
                    e.op_id == m.op_id || e.idempotency_key.as_ref() == Some(&m.idempotency_key)
                })
                || !expired(e.created_at_ms / 1000)
        });
        report.expired_journal_entries = total - entries.len();
        let mut protected: BTreeSet<_> = entries
            .iter()
            .flat_map(|e| e.backup_refs.iter().cloned())
            .collect();
        protected.extend(in_place.and_then(|m| m.backup_ref));
        if let Some(m) = own {
            protected.extend(m.backup_refs);
        }
        if let Some(op) = subtree_op {
            protected.extend(op.backup_refs);
        }
        if let Some(branch_payload::PendingBranchOpMarker {
            action: branch_payload::PendingBranchOpAction::Delete { backup_ref, .. },
            ..
        }) = branch_op
        {
            protected.insert(backup_ref);
        }
        if let Some(p) = pending {
            protected.extend(p.exchange_refs)
        }
        if !dry_run && report.expired_journal_entries > 0 {
            persist(common, &entries)?;
        }
        for rec in refs {
            let name = rec.refname;
            if protected.contains(&name)
                || floor
                    .zip(rec.created_at_epoch_secs)
                    .is_some_and(|(f, t)| t >= f)
            {
                report.protected_active_refs += 1;
                continue;
            }
            let Some(ts) = rec.created_at_epoch_secs.filter(|_| !rec.is_symbolic) else {
                report.preserved_unknown_age_refs += 1;
                continue;
            };
            if !expired(ts) {
                continue;
            }
            if !dry_run {
                let out =
                    backup_refs::git(common, &["update-ref", "--no-deref", "-d", &name, &rec.oid])?;
                if !out.success {
                    report.failed_backup_refs.push(format!(
                        "{name}: {}",
                        String::from_utf8_lossy(&out.stderr).trim()
                    ));
                    continue;
                }
            }
            report.expired_backup_refs.push(name);
        }
        Ok(report)
    };
    if dry_run {
        without_preview_writes(run)
    } else {
        let _guard = acquire_journal_lock(common)?;
        run()
    }
}
pub(crate) fn post_mutation_journal_err(
    op: &str,
    subject: &str,
    before_oid: &str,
    after_oid: &str,
    backup_ref: &str,
    err: WtError,
) -> WtError {
    invalid(format!(
        "{op} already updated {subject} from {before_oid} to {after_oid} (recovery ref `{backup_ref}`), but recording ops-journal failed: {err}; do not blindly retry — inspect `{backup_ref}`"
    ))
}

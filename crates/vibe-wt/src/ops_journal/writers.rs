#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
);
use super::*;
pub(crate) fn record_subtree_journal_idempotent(
    common: &Path,
    verb: JournalVerb,
    idempotency_key: String,
    summary: String,
    payload: SubtreeUndoPayload,
    backup_refs: Vec<String>,
    group_id: Option<String>,
    after_append: impl FnOnce() -> WtResult<()>,
) -> WtResult<String> {
    let guard = acquire_journal_lock(common)?;
    let mut e = JournalEntry::new(verb, true, summary);
    e.idempotency_key = Some(idempotency_key);
    e.subtree_payload = Some(payload);
    e.backup_refs = backup_refs;
    e.group_id = group_id;
    let op_id = append_entry_locked(common, &guard, &e)?;
    drop(guard);
    after_append()?;
    Ok(op_id)
}
pub(crate) enum JournalDurableState {
    Durable(String),
    NotPublished,
    Unknown(String),
}
pub(crate) fn probe_subtree_journal_durable(common: &Path, key: &str) -> JournalDurableState {
    let read = || {
        let _guard = acquire_journal_lock(common)?;
        list_entries(common)
    };
    match read() {
        Ok(entries) => match entries
            .iter()
            .find(|e| e.idempotency_key.as_deref() == Some(key))
        {
            Some(e) => JournalDurableState::Durable(e.op_id.clone()),
            None => JournalDurableState::NotPublished,
        },
        Err(e) => JournalDurableState::Unknown(e.to_string()),
    }
}
/// Append the whole subtree operation atomically as one undo step.
/// ```
/// let _ = vibe_wt::ops_journal::record_subtree_journal;
/// ```
pub fn record_subtree_journal(
    common: &Path,
    verb: JournalVerb,
    summary: String,
    payload: SubtreeUndoPayload,
    backup_refs: Vec<String>,
    group_id: Option<String>,
) -> WtResult<String> {
    if !matches!(
        (&verb, &payload),
        (JournalVerb::SubtreeCopy, SubtreeUndoPayload::Copy { .. })
            | (JournalVerb::SubtreeMove, SubtreeUndoPayload::Move { .. })
    ) {
        return Err(invalid("subtree verb/payload mismatch"));
    }
    let mut e = JournalEntry::new(verb, true, summary);
    e.subtree_payload = Some(payload);
    e.backup_refs = backup_refs;
    e.group_id = group_id;
    append_entry(common, &e)
}
use std::sync::atomic::{AtomicU64, Ordering};
const DIR: &str = "vwt/in-flight-backups";
#[derive(Serialize, Deserialize)]
struct Reservation {
    started_at_epoch_secs: u64,
}
pub(crate) struct InFlightBackupScope {
    _lock: File,
    path: PathBuf,
}
fn now() -> WtResult<u64> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(invalid)?
        .as_secs())
}
impl InFlightBackupScope {
    pub(crate) fn enter(common: &Path) -> WtResult<Self> {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        journal::dir(&common.join("vwt"))?;
        let dir = common.join(DIR);
        journal::dir(&dir)?;
        loop {
            let path = dir.join(format!(
                "{}-{}.lock",
                std::process::id(),
                SEQ.fetch_add(1, Ordering::Relaxed)
            ));
            let file = match File::create_new(&path) {
                Ok(f) => f,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(WtError::io(path, e)),
            };
            file.try_lock().map_err(invalid)?;
            let guard = Self { _lock: file, path };
            journal::json(
                &guard.path.with_extension("json"),
                &Reservation {
                    started_at_epoch_secs: now()?.saturating_sub(2),
                },
            )?;
            return Ok(guard);
        }
    }
}
impl Drop for InFlightBackupScope {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.path.with_extension("json"));
        let _ = fs::remove_file(&self.path);
        let _ = self._lock.unlock();
    }
}
pub(super) fn floor(common: &Path, dry: bool) -> WtResult<Option<u64>> {
    let dir = common.join(DIR);
    if metadata(&dir)?.is_none() {
        return Ok(None);
    }
    crate::ops_trash::dir_identity_nofollow(&dir)?;
    let mut stems = BTreeSet::new();
    for item in fs::read_dir(&dir).map_err(invalid)? {
        let p = item.map_err(invalid)?.path();
        if !matches!(
            p.extension().and_then(|v| v.to_str()),
            Some("json" | "lock")
        ) {
            return Ok(Some(0));
        }
        stems.insert(p.with_extension("lock"));
    }
    let mut min = None;
    for lock in stems {
        let json = lock.with_extension("json");
        let Some(r) = open(&json, false)
            .ok()
            .and_then(|f| serde_json::from_reader::<_, Reservation>(f.take(4096)).ok())
        else {
            return Ok(Some(0));
        };
        let t = r.started_at_epoch_secs;
        if dry {
            if t < now()?.saturating_sub(3600) {
                continue;
            }
        } else {
            let Ok(f) = open(&lock, false) else {
                return Ok(Some(0));
            };
            match f.try_lock() {
                Ok(()) => {
                    fs::remove_file(json).map_err(invalid)?;
                    fs::remove_file(lock).map_err(invalid)?;
                    continue;
                }
                Err(fs::TryLockError::WouldBlock) => {}
                Err(e) => return Err(invalid(e)),
            }
        }
        min = Some(t.min(min.unwrap_or(t)));
    }
    Ok(min)
}
pub(crate) fn read_pending_merge_undo_readonly(common: &Path) -> WtResult<Option<String>> {
    #[derive(Deserialize)]
    struct View {
        op_id: String,
        phase: String,
    }
    let Some(bytes) = read_optional(common, "vwt/journal/undo-merge.json", 1048576)? else {
        return Ok(None);
    };
    let v: View = serde_json::from_slice(&bytes).map_err(invalid)?;
    if v.op_id.trim().is_empty() {
        return Err(invalid("empty merge undo id"));
    }
    Ok((v.phase != "done").then_some(v.op_id))
}
fn record(common: &Path, e: &JournalEntry) -> WtResult<String> {
    append_entry(common, e).map_err(|err| {
        post_mutation_journal_err(
            &e.summary,
            e.branch.as_deref().unwrap_or("worktree"),
            e.before_oid.as_deref().unwrap_or("previous"),
            e.after_oid.as_deref().unwrap_or("current"),
            &e.backup_refs.join(", "),
            err,
        )
    })
}
fn nodes(e: &mut JournalEntry, removed: &[crate::ops_remove::RemovedNodeSummary]) -> WtResult<()> {
    e.removed_nodes =
        serde_json::from_value(serde_json::to_value(removed).map_err(invalid)?).map_err(invalid)?;
    for b in removed.iter().filter_map(|n| n.backup_ref.as_ref()) {
        if !e.backup_refs.contains(b) {
            e.backup_refs.push(b.clone())
        }
    }
    Ok(())
}
pub(crate) fn record_remove_journal(
    common: &Path,
    r: &crate::RemoveReport,
) -> WtResult<Option<String>> {
    if r.removed_nodes.is_empty() {
        return Ok(None);
    }
    let mut e = JournalEntry::new(
        JournalVerb::Remove,
        true,
        format!("removed {}", r.worktree_path.display()),
    );
    nodes(&mut e, &r.removed_nodes)?;
    record(common, &e).map(Some)
}
pub(crate) fn record_merge_journal(
    common: &Path,
    r: &crate::MergeReport,
    source: PathBuf,
    before: String,
    after: String,
    target_backup: Option<String>,
    removed: &[crate::ops_remove::RemovedNodeSummary],
    extra: MergeUndoExtra,
) -> WtResult<String> {
    let mut e = JournalEntry::new(
        JournalVerb::Merge,
        true,
        format!("merged {} into {}", r.source_branch, r.target_branch),
    );
    e.branch = Some(r.source_branch.clone());
    e.group_id = r.group_id.clone();
    e.backup_refs.extend(
        extra
            .extra_deleted_branches
            .iter()
            .map(|b| b.backup_ref.clone()),
    );
    e.merge_extra = Some(extra);
    e.worktree_path = Some(source);
    e.after_oid = Some(after);
    e.before_oid = Some(before);
    e.target_before_oid = Some(r.old_target_oid.clone());
    e.target_after_oid = Some(r.new_target_oid.clone());
    e.target_branch = Some(r.target_branch.clone());
    e.target_worktree_path = r.target_worktree_synced.clone();
    e.backup_refs.extend(r.backup_ref.clone());
    e.backup_refs.extend(target_backup);
    nodes(&mut e, removed)?;
    record(common, &e)
}
pub(crate) fn record_deferred_merge_journal(
    common: &Path,
    r: &crate::MergeReport,
    source_oid: String,
    target_backup: String,
) -> WtResult<String> {
    let mut e = JournalEntry::new(
        JournalVerb::Merge,
        true,
        format!("merged {} into {}", r.source_branch, r.target_branch),
    );
    e.branch = Some(r.source_branch.clone());
    e.before_oid = Some(source_oid.clone());
    e.after_oid = Some(source_oid);
    e.target_branch = Some(r.target_branch.clone());
    e.target_before_oid = Some(r.old_target_oid.clone());
    e.target_after_oid = Some(r.new_target_oid.clone());
    e.target_worktree_path = r.target_worktree_synced.clone();
    e.backup_refs.extend(r.backup_ref.clone());
    e.backup_refs.push(target_backup);
    e.group_id = r.group_id.clone();
    e.merge_extra = Some(MergeUndoExtra {
        deferred_source_only: true,
        ..Default::default()
    });
    record(common, &e)
}
pub(crate) fn record_publish_journal(
    common: &Path,
    p: &Path,
    b: &str,
    old: Option<&str>,
    head: &str,
    dest: String,
    save: String,
) -> WtResult<String> {
    let mut e = JournalEntry::new(
        JournalVerb::Publish,
        false,
        format!("published `{b}` to `{dest}`"),
    );
    e.non_undoable_reason = Some(format!(
        "remote push already published `{b}` to `{dest}`; push a revert or follow-up commit explicitly"
    ));
    e.worktree_path = Some(crate::git::canonicalize_with_parents(p));
    e.branch = Some(b.into());
    e.before_oid = old.map(str::to_owned);
    e.after_oid = Some(head.into());
    e.target_branch = Some(dest);
    e.backup_refs.push(save);
    record(common, &e)
}
pub(crate) fn record_relocate_journal(
    common: &Path,
    id: &str,
    old: &Path,
    new: &Path,
) -> WtResult<String> {
    let mut e = JournalEntry::new(
        JournalVerb::Relocate,
        false,
        format!("relocated `{}` to `{}`", old.display(), new.display()),
    );
    e.non_undoable_reason = Some(format!(
        "physical worktree folder relocation is not auto-undone; run `vwt relocate {} --to {}` to move it back",
        new.display(),
        old.display()
    ));
    e.idempotency_key = Some(format!("relocate:{id}"));
    e.worktree_path = Some(new.into());
    e.swap_other_path = Some(old.into());
    record(common, &e)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inflight_backup_scope_survives_history_zero_gc_across_both_barrier_interleavings() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path();
        let repo = test_repo(p);
        let c = &repo.git_common_dir;
        let oid = repo.git_checked(p, &["rev-parse", "HEAD"]).unwrap();
        let reserve = || {
            let scope = InFlightBackupScope::enter(c).unwrap();
            let name = backup_refs::create_unified_backup_ref_at_common(c, "main", &oid).unwrap();
            (scope, name)
        };
        let (scope, name) = reserve();
        assert!(
            gc_expired_history_with_hook(&repo, 0, false, || {})
                .unwrap()
                .protected_active_refs
                >= 1
        );
        assert_eq!(repo.git_checked(p, &["rev-parse", &name]).unwrap(), oid);
        drop(scope);
        let mut cell = None;
        gc_expired_history_with_hook(&repo, 0, false, || cell = Some(reserve())).unwrap();
        let (_guard, name) = cell.unwrap();
        assert_eq!(repo.git_checked(p, &["rev-parse", &name]).unwrap(), oid);
    }
}

#[cfg(test)]
pub(crate) fn test_repo(p: &Path) -> RepoContext {
    assert!(
        std::process::Command::new("git")
            .args(["init", "-b", "main"])
            .current_dir(p)
            .status()
            .unwrap()
            .success()
    );
    let repo = RepoContext::discover(p).unwrap();

    repo.git_checked(
        p,
        &[
            "-c",
            "user.name=T",
            "-c",
            "user.email=t@example.org",
            "commit",
            "--allow-empty",
            "-m",
            "base",
        ],
    )
    .unwrap();
    repo
}

pub(crate) fn relocate_journal_id(
    stage: &Path,
    trash: &Path,
    new: &Path,
    explicit: &str,
) -> WtResult<String> {
    let suffix = |p: &Path, prefix: &str| {
        p.file_name()?
            .to_str()?
            .strip_prefix(prefix)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    let sid = suffix(stage, ".vwt-stage-");
    let tid = suffix(trash, ".vwt-quarantine-");
    let id = sid.filter(|s| Some(s) == tid.as_ref()).ok_or_else(|| {
        crate::lock_guard::refused(
            new,
            "missing or mismatched stage/quarantine ID in relocate journal",
        )
    })?;
    if !explicit.is_empty() && explicit != id {
        return Err(crate::lock_guard::refused(
            new,
            "relocate journal id mismatches stage/quarantine suffix",
        ));
    }
    Ok(id)
}

#[cfg(test)]
pub(crate) fn remove_topic(m: &Path) -> String {
    let report = crate::run_remove(
        &m,
        &crate::WtEnv::empty(),
        &crate::RemoveOptions {
            target: Some("topic".into()),
            foreground: true,
            ..Default::default()
        },
    )
    .unwrap();
    report.trash_id.unwrap()
}

#[cfg(test)]
pub(crate) fn linked_fixture() -> (tempfile::TempDir, RepoContext, PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().join("main");
    let linked = t.path().join("linked");
    fs::create_dir(&root).unwrap();
    let repo = crate::git::audit::without_preview_writes(|| {
        let repo = crate::ops_journal::writers::test_repo(&root);
        repo.git_checked(
            &root,
            &["worktree", "add", "-b", "topic", linked.to_str().unwrap()],
        )?;
        Ok(repo)
    })
    .unwrap();
    (t, repo, linked)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PendingEndpointView {
    root: PathBuf,
    admin: PathBuf,
    branch: String,
    oid: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PendingPromoteView {
    id: String,
    a: PendingEndpointView,
    b: PendingEndpointView,
    phase: String,
    #[serde(default)]
    undo_of_op_id: Option<String>,
}
pub(crate) struct PendingPromoteProtection {
    pub(crate) idempotency_key: String,
    pub(crate) undo_of_op_id: Option<String>,
    pub(crate) exchange_refs: Vec<String>,
}
pub(crate) fn read_pending_promote_readonly(
    common: &Path,
) -> WtResult<Option<PendingPromoteProtection>> {
    let bad = |reason: String| WtError::InvalidInput {
        field: "promote-journal".into(),
        reason,
    };
    let Some(bytes) = read_optional(common, "vwt/journal/promote.json", 1024 * 1024)
        .map_err(|e| bad(e.to_string()))?
    else {
        return Ok(None);
    };
    let v: PendingPromoteView = serde_json::from_slice(&bytes).map_err(|e| bad(e.to_string()))?;
    if v.undo_of_op_id
        .as_ref()
        .is_some_and(|s| s.trim().is_empty())
        || backup_refs::parse_promote_exchange_id(&v.id).is_none()
        || !matches!(
            v.phase.as_str(),
            "planned" | "detach-b" | "switch-a" | "switch-b" | "done"
        )
        || v.a.root == v.b.root
        || v.a.branch == v.b.branch
        || [&v.a, &v.b].iter().any(|e| {
            !e.root.is_absolute()
                || !e.admin.is_absolute()
                || e.branch.trim().is_empty()
                || crate::git::validate_branch_name(&e.branch).is_err()
                || !backup_refs::valid_oid(&e.oid)
        })
    {
        return Err(bad("invalid promotion state".into()));
    }
    if v.phase == "done" {
        return Ok(None);
    }
    let mut refs = Vec::new();
    for (side, e) in [("a", v.a), ("b", v.b)] {
        refs.extend(backup_refs::exchange_names(&e.branch, &v.id, side));
    }
    Ok(Some(PendingPromoteProtection {
        idempotency_key: format!("promote:{}", v.id),
        undo_of_op_id: v.undo_of_op_id,
        exchange_refs: refs,
    }))
}

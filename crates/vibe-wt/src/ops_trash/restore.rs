specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
);
use super::*;
use crate::{
    config::ResolvedConfig,
    env::WtEnv,
    git::{RepoContext, canonicalize_with_parents},
    ops_merge::resolve_ref_commit,
    slots::SlotAllocator,
};
use ledger::Record;
// A token is armed at creation or persist, even if directory sync later fails.
pub(crate) fn write_tracked_regular_file(
    parent: &Path,
    parent_id: (u64, u64),
    target: &Path,
    prior: Option<((u64, u64, u64), &[u8])>,
    bytes: &[u8],
    halt: bool,
    written: &mut Option<WrittenFileToken>,
    hook: impl FnOnce(),
    fail_sync: bool,
) -> WtResult<()> {
    use io::Write;
    let verify = || {
        if dir_identity_nofollow(parent)? != parent_id {
            return Err(refused(parent, "changed parent"));
        }
        Ok(())
    };
    verify()?;
    if let Some((id, old)) = prior {
        let mut tmp =
            tempfile::NamedTempFile::new_in(parent).map_err(|e| WtError::io(parent, e))?;
        tmp.write_all(bytes)
            .and_then(|()| tmp.as_file().sync_all())
            .map_err(|e| WtError::io(target, e))?;
        let new_id = handle_identity(tmp.as_file(), target)?;
        hook();
        verify()?;
        if !read_verified_regular_nofollow(target, id).is_ok_and(|cur| cur == old) {
            if halt {
                *written=Some(Err("concurrent in-place edit or replacement detected after temp sync before persist".to_owned()))
            }
            return Err(refused(
                target,
                "concurrent file drift detected before persist",
            ));
        }
        tmp.persist(target)
            .map_err(|e| WtError::io(target, e.error))?;
        *written = Some(Ok((new_id, bytes.to_vec())));
    } else {
        hook();
        verify()?;
        let mut opts = OpenOptions::new();
        opts.read(true).write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            opts.custom_flags(
                windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT,
            );
        }
        let mut f = opts.open(target).map_err(|e| {
            if halt {
                *written = Some(Err(
                    "unexpected destination appeared before exclusive create".to_owned(),
                ))
            }
            WtError::io(target, e)
        })?;
        *written = Some(Err(
            "exclusive file created; awaiting verified write".to_owned()
        ));
        handle_identity(&f, target)?;
        f.write_all(bytes).map_err(|e| WtError::io(target, e))?;
        f.sync_all().map_err(|e| WtError::io(target, e))?;
        *written = Some(Ok((handle_identity(&f, target)?, bytes.to_vec())));
    }
    if fail_sync {
        return Err(refused(parent, "simulated sync failure"));
    }
    journal::sync_dir(parent)
}

/// Restore transaction TrashRestoreFailpoint.
/// ```
/// let _ = std::mem::size_of::<vibe_wt::ops_trash::TrashRestoreFailpoint>();
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TrashRestoreFailpoint {
    ReplaceAdminAfterPublishBeforeRollback,
    #[default]
    None,
    InjectPreAddForeignGitDir,
    SimulateMissingAdminProofAfterAdd,
    ReplaceAdminBeforeRollback,
    AfterGitRegister,
    InjectOccupiedDestBeforePublish,
    InjectLateEnvCreationBeforeEnvWrite,
    EditSourceEnvAfterTempSyncBeforePersist,
    AfterEnvPersistBeforeSync,
    ReplaceSourceEnvWithForeignRegularBeforeRollback,
    EditSourceEnvSameLengthInPlaceBeforeRollback,
    AfterPublishBeforeCommit,
    BeforeLedgerPersist,
    AfterLedgerPersistSyncError,
    IndeterminateLedgerReloadAfterSaveError,
}

/// Restore transaction TrashRestoreReport.
/// ```
/// let _ = std::mem::size_of::<vibe_wt::ops_trash::TrashRestoreReport>();
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrashRestoreReport {
    pub dry_run: bool,
    pub id: String,
    pub worktree_path: PathBuf,
    pub branch: Option<String>,
    pub head_oid: Option<String>,
    pub restored_slot: Option<u32>,
    pub preserved_outside_git: Vec<String>,
    pub restored_symlinks: usize,
    pub omitted_truncated_symlinks: usize,
}

/// Restore a ready ledger entry, defaulting to the most recent.
/// ```
/// let _ = vibe_wt::ops_trash::trash_restore;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn trash_restore(
    cwd: &Path,
    env: &WtEnv,
    id: Option<&str>,
    dry_run: bool,
) -> WtResult<TrashRestoreReport> {
    trash_restore_with_failpoint(cwd, env, id, dry_run, TrashRestoreFailpoint::None)
}
/// Fault injection for isolated restore fixtures.
/// ```
/// let _ = vibe_wt::ops_trash::trash_restore_with_failpoint;
/// ```
#[doc(hidden)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn trash_restore_with_failpoint(
    cwd: &Path,
    env: &WtEnv,
    id: Option<&str>,
    dry_run: bool,
    failpoint: TrashRestoreFailpoint,
) -> WtResult<TrashRestoreReport> {
    let run = |env: &WtEnv| {
        let repo = RepoContext::discover(cwd)?;
        let common = &repo.git_common_dir;
        let r = select(common, id)?;
        let cfg = ResolvedConfig::load(
            &repo,
            repo.worktree_root.as_deref(),
            env,
            &Default::default(),
        )?;
        let alloc = SlotAllocator::new(common, &repo.repo_name, cfg.port_stride);
        let restored_symlinks = if dry_run {
            preflight(&repo, &r)?;
            if let Some(s) = r.slot {
                alloc.can_claim_exact_slot_unlocked(&repo, &r.source, s)?
            }
            r.evicted_symlinks.len()
        } else {
            restore_tx::execute(&repo, &alloc, &r, failpoint)?
        };
        Ok(TrashRestoreReport {
            dry_run,
            id: r.id,
            worktree_path: r.source,
            branch: r.branch,
            head_oid: r.head_oid,
            restored_slot: r.slot,
            preserved_outside_git: r.preserved_outside_git,
            restored_symlinks,
            omitted_truncated_symlinks: r
                .evicted_symlinks_total
                .saturating_sub(r.evicted_symlinks.len()),
        })
    };
    if dry_run {
        let mut offline_env = env.clone();
        offline_env.offline = true;
        crate::git::audit::without_preview_writes(|| run(&offline_env))
    } else {
        run(env)
    }
}
pub(super) fn select(common: &Path, id: Option<&str>) -> WtResult<Record> {
    if let Some(key) = id
        && ledger::id(Path::new(key))? != key
    {
        return Err(refused(common, "invalid trash id"));
    }
    ledger::records(common)?
        .into_iter()
        .filter(|r| r.phase == "ready" && id.is_none_or(|key| key == r.id))
        .max_by(|a, b| (a.created_at_ms, &a.id).cmp(&(b.created_at_ms, &b.id)))
        .ok_or_else(|| refused(common, "no matching ready trash record"))
}
pub(super) type Snapshot = Option<(Vec<u8>, (u64, u64, u64))>;
pub(super) fn snapshot(p: &Path) -> WtResult<Snapshot> {
    use io::Read;
    if absent(p) {
        return Ok(None);
    }
    let mut f = open_regular_nofollow(p, false, None)?;
    let id = handle_identity(&f, p)?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf).map_err(|e| WtError::io(p, e))?;
    Ok(Some((buf, id)))
}
pub(super) fn absent(p: &Path) -> bool {
    matches!(fs::symlink_metadata(p),Err(e) if e.kind()==io::ErrorKind::NotFound)
}
pub(super) fn parents(p: &Path) -> WtResult<()> {
    if !p.is_absolute()
        || p.to_string_lossy()
            .split(std::path::is_separator)
            .any(|s| matches!(s, "." | ".."))
    {
        return Err(refused(p, "unsafe restore path"));
    }
    for a in p.ancestors().skip(1).collect::<Vec<_>>().into_iter().rev() {
        ledger::dir_identity(a)?;
    }
    Ok(())
}
pub(super) struct Plan {
    pub(super) payload: PathBuf,
    pub(super) old_git: Snapshot,
    pub(super) old_env: Snapshot,
    pub(super) placeholder: Option<(u64, u64)>,
    pub(super) head: String,
    pub(super) create: bool,
}
pub(super) fn preflight(repo: &RepoContext, r: &Record) -> WtResult<Plan> {
    let common = &repo.git_common_dir;
    let src = &r.source;
    parents(src)?;
    let payload = validate_staged_payload(common, r)?;
    let old_git = snapshot(&payload.join(".git"))?;
    let old_env = snapshot(&payload.join(".env.vwt"))?;
    let mut seen = std::collections::BTreeSet::new();
    for link in &r.evicted_symlinks {
        let rel = Path::new(&link.rel_path);
        if link.target.is_empty()
            || link.target.contains('\0')
            || is_protected_secret_or_config_path(rel)
            || rel
                .iter()
                .any(|s| s.to_string_lossy().to_ascii_lowercase().starts_with(".vwt"))
            || !seen.insert(rel)
        {
            return Err(refused(rel, "unsafe evicted symlink"));
        }
        let dest = payload.join(rel);
        parents(&dest)?;
        if !absent(&dest) {
            return Err(refused(&dest, "occupied symlink destination"));
        }
    }
    let live = repo.list_worktrees()?;
    if live
        .iter()
        .any(|w| canonicalize_with_parents(&w.path) == canonicalize_with_parents(src))
    {
        return Err(refused(src, "already registered"));
    }
    let placeholder = if absent(src) {
        None
    } else {
        let id = ledger::dir_identity(src)?;
        if fs::read_dir(src)
            .map_err(|e| WtError::io(src, e))?
            .next()
            .is_some()
        {
            return Err(refused(src, "destination not empty"));
        }
        Some(id)
    };
    let head = r
        .head_oid
        .clone()
        .ok_or_else(|| refused(src, "missing HEAD"))?;
    if !matches!(head.len(), 40 | 64)
        || !head.bytes().all(|c| c.is_ascii_hexdigit())
        || repo.git_checked(
            common,
            &["rev-parse", "--verify", &format!("{head}^{{commit}}")],
        )? != head
    {
        return Err(refused(src, "invalid commit"));
    }
    let mut create = false;
    if let Some(b) = &r.branch {
        let full = format!("refs/heads/{b}");
        if b.starts_with('-')
            || repo.git_checked(common, &["check-ref-format", "--branch", b])? != *b
            || live.iter().any(|w| w.branch.as_ref() == Some(b))
            || repo.git(common, &["symbolic-ref", "-q", &full])?.success
        {
            return Err(refused(src, "invalid or checked out branch"));
        }
        match resolve_ref_commit(repo, &full)? {
            None => create = true,
            Some(oid) if oid == head => {}
            _ => return Err(refused(src, "branch diverged")),
        }
    }
    if r.slot == Some(0) {
        return Err(refused(src, "primary slot cannot be restored"));
    }
    Ok(Plan {
        payload,
        old_git,
        old_env,
        placeholder,
        head,
        create,
    })
}

pub(crate) struct ValidatedUndoTrashToken {
    pub(crate) payload_path: PathBuf,
    record: Record,
    old_git_sha256: Option<String>,
    rewind_to_oid: Option<String>,
}
impl ValidatedUndoTrashToken {
    pub(crate) fn trash_id(&self) -> &str {
        &self.record.id
    }
    pub(crate) fn payload_identity(&self) -> (u64, u64) {
        self.record.identity
    }
    pub(crate) fn old_git_sha256(&self) -> Option<&str> {
        self.old_git_sha256.as_deref()
    }
}
pub(super) fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(bytes))
}
pub(crate) enum TrashNodeDisposition {
    ReadyExists,
    VerifiedDrainedOrAbsent,
}
fn matches_record(
    r: &Record,
    src: &Path,
    b: Option<&str>,
    oid: Option<&str>,
    slot: Option<u32>,
) -> WtResult<()> {
    if canonicalize_with_parents(&r.source) != canonicalize_with_parents(src)
        || r.branch.as_deref() != b
        || r.head_oid.as_deref() != oid
        || r.slot != slot
    {
        return Err(refused(src, "trash metadata mismatch"));
    }
    Ok(())
}
pub(crate) fn classify_undo_trash_id_readonly(
    common: &Path,
    id: Option<&str>,
    purged: bool,
    src: &Path,
    b: Option<&str>,
    oid: Option<&str>,
    slot: Option<u32>,
) -> WtResult<TrashNodeDisposition> {
    use TrashNodeDisposition::*;
    let Some(tid) = id else {
        return if purged {
            Ok(VerifiedDrainedOrAbsent)
        } else {
            Err(refused(src, "missing trash_id on non-purged removal"))
        };
    };
    let p = ledger_path(common, tid)?;
    if absent(&p) {
        return Ok(VerifiedDrainedOrAbsent);
    }
    let r = ledger::load(&p)?;
    matches_record(&r, src, b, oid, slot)?;
    match r.phase.as_str() {
        "ready" => Ok(ReadyExists),
        "done" if verify_staging_payload_absent_nofollow(common, &r)? => {
            Ok(VerifiedDrainedOrAbsent)
        }
        "done" => Err(refused(&p, "drained record still has staged payload")),
        _ => Err(refused(&p, "unexpected trash phase")),
    }
}
pub(super) fn ledger_path(c: &Path, id: &str) -> WtResult<PathBuf> {
    if ledger::id(Path::new(id))? != id {
        return Err(refused(c, "invalid trash id"));
    }
    for d in [c.join("vwt"), trash_root(c), trash_root(c).join("ledger")] {
        if absent(&d) {
            break;
        }
        ledger::dir_identity(&d)?;
    }
    Ok(ledger::record_path(c, id))
}
pub(crate) fn preflight_undo_trash_token_readonly(
    repo: &RepoContext,
    alloc: &SlotAllocator,
    id: &str,
    src: &Path,
    b: Option<&str>,
    oid: Option<&str>,
    slot: Option<u32>,
    rewind: Option<&str>,
    owns: bool,
) -> WtResult<ValidatedUndoTrashToken> {
    crate::git::audit::without_preview_writes(|| {
        let record = select(&repo.git_common_dir, Some(id))?;
        matches_record(&record, src, b, oid, slot)?;
        let plan = preflight_with_rewind(repo, &record, rewind)?;
        if let Some(s) = slot {
            alloc.can_claim_exact_slot_with_lease_ownership(repo, src, s, owns)?;
        }
        Ok(ValidatedUndoTrashToken {
            payload_path: plan.payload,
            record,
            old_git_sha256: plan.old_git.map(|(b, _)| sha256_hex(&b)),
            rewind_to_oid: rewind.map(str::to_owned),
        })
    })
}
pub(super) fn preflight_with_rewind(
    repo: &RepoContext,
    r: &Record,
    rewind: Option<&str>,
) -> WtResult<Plan> {
    let plan = preflight(repo, r)?;
    if let Some(to) = rewind.filter(|to| *to != plan.head) {
        crate::ops_undo::verify_payload(repo, &plan.payload, &plan.head, to)?;
    }
    Ok(plan)
}
pub(crate) fn trash_restore_with_held_leases(
    repo: &RepoContext,
    alloc: &SlotAllocator,
    t: &ValidatedUndoTrashToken,
    fp: TrashRestoreFailpoint,
) -> Result<usize, (WtError, bool)> {
    restore_tx::execute_with_held_leases(
        repo,
        alloc,
        &t.record,
        t.rewind_to_oid.as_deref(),
        Some(t.old_git_sha256()),
        fp,
    )
}
pub(crate) enum UndoTrashLockProbe {
    CommittedSource,
    ProvenRolledBackReady,
    HaltedOrForeign(String),
}
pub(crate) fn inspect_or_reconcile_undo_trash_under_lock(
    repo: &RepoContext,
    alloc: &SlotAllocator,
    id: &str,
    identity: (u64, u64),
    digest: Option<&str>,
    pre: Option<&str>,
    src: &Path,
    b: Option<&str>,
    expected_head_oid: Option<&str>,
    final_oid: &str,
    slot: Option<u32>,
    proof: Option<bool>,
    commit: bool,
) -> WtResult<UndoTrashLockProbe> {
    use UndoTrashLockProbe::*;
    let c = &repo.git_common_dir;
    parents(src)?;
    let p = ledger_path(c, id)?;
    let _lock =
        acquire_trash_lock(&trash_lock_path(c), true)?.ok_or_else(|| refused(c, "trash locked"))?;
    let before = ledger::load(&p)?;
    matches_record(&before, src, b, expected_head_oid, slot)?;
    if before.identity != identity || !matches!(before.phase.as_str(), "ready" | "restored") {
        return Err(refused(src, "trash identity changed"));
    }
    let missing = verify_staging_payload_absent_nofollow(c, &before)?;
    let _guards = undo_volumes(c, &before, missing)?;
    let mut r = ledger::load(&p)?;
    if !restore_tx::same(&before, &r) || missing != verify_staging_payload_absent_nofollow(c, &r)? {
        return Err(refused(src, "ledger changed"));
    }
    if missing
        && !absent(src)
        && ledger::dir_identity(src)? == identity
        && crate::ops_remove::gates::verify_ownership_backlink(repo, src).is_ok()
        && repo.git_checked(src, &["rev-parse", "HEAD"])? == final_oid
        && b.is_some_and(|b| {
            repo.git_checked(src, &["symbolic-ref", "-q", "HEAD"]).ok()
                == Some(format!("refs/heads/{b}"))
        })
    {
        if commit {
            if let Some(s) = slot {
                alloc.reconcile_restored(src, b.unwrap_or_default(), s)?
            }
            if r.phase != "restored" {
                r.phase = "restored".into();
                ledger::save_bounded_record(&p, &mut r)?;
            }
        }
        return Ok(CommittedSource);
    }
    if proof != Some(false)
        && !missing
        && r.phase == "ready"
        && snapshot(&validate_staged_payload(c, &r)?.join(".git"))?
            .map(|(x, _)| sha256_hex(&x))
            .as_deref()
            == digest
        && crate::ops_undo::rolled_back(repo, alloc, src, slot, b, pre)?
    {
        return Ok(ProvenRolledBackReady);
    }
    Ok(HaltedOrForeign(
        "cannot prove rollback or restored checkout identity".into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn token_to_lock_staged_git_edit_and_ledger_substitution_refuse_before_publish() {
        let (_tmp, repo, src) = crate::ops_journal::writers::linked_fixture();
        let c = &repo.git_common_dir;
        let alloc = SlotAllocator::new(c, &repo.repo_name, 100);
        let id = crate::ops_journal::writers::remove_topic(&repo.repo_root);
        let _l = crate::lease::acquire_mutation_lease_guard(c, &src, "wait").unwrap();
        let _x = journal::lease(c).unwrap();
        let mut r = select(c, Some(&id)).unwrap();
        let build = preflight_undo_trash_token_readonly;
        let oid = r.head_oid.as_deref();
        let b = Some("topic");
        let t = build(&repo, &alloc, &id, &src, b, oid, r.slot, None, true).unwrap();
        let git = derived_payload(c, &r).unwrap().join(".git");
        let bytes = fs::read(&git).unwrap();
        let slots = alloc.list_unlocked().unwrap();
        let check = |why: &str| {
            let (e, ok) =
                trash_restore_with_held_leases(&repo, &alloc, &t, TrashRestoreFailpoint::None)
                    .unwrap_err();
            assert!(ok && e.to_string().contains(why), "{e}");
            assert!(absent(&src));
            assert_eq!(slots, alloc.list_unlocked().unwrap());
            select(c, Some(&id)).unwrap();
        };
        fs::write(&git, "other").unwrap();
        check("staged .git changed before locked restore");
        fs::write(&git, bytes).unwrap();
        r.created_at_ms += 1;
        ledger::save_bounded_record(&ledger::record_path(c, &id), &mut r).unwrap();
        check("ledger changed");
    }
}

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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrashRestoreFailpoint {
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
fn snapshot(p: &Path) -> WtResult<Snapshot> {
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

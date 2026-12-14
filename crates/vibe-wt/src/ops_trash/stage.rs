//! Stage-lock ownership spans rename, eviction and Git detach.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
);
use super::{ledger::*, *};

/// Default retention in seconds.
/// ```
/// assert_eq!(vibe_wt::ops_trash::DEFAULT_TRASH_RETENTION_SECS,86400);
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub const DEFAULT_TRASH_RETENTION_SECS: u64 = 86_400;
/// Metadata and retention policy for one worktree.
/// ```
/// assert!(vibe_wt::ops_trash::TrashStageOptions::default().retention.is_some());
/// ```
#[derive(Debug, Clone)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct TrashStageOptions {
    /// None or zero permits immediate draining.
    pub retention: Option<Duration>,
    /// Keep the original working directory usable.
    pub leave_placeholder: bool,
    /// Original branch.
    pub branch: Option<String>,
    /// Original commit.
    pub head_oid: Option<String>,
    /// Original slot.
    pub slot: Option<u32>,
    /// Frozen cache evidence.
    pub plan: Option<PreTrashPlan>,
    /// Simulate a cross-device rename.
    pub force_exdev_for_test: bool,
    /// Simulate interruption before ready publication.
    pub fail_publish_ready_for_test: bool,
}
impl Default for TrashStageOptions {
    fn default() -> Self {
        Self {
            retention: Some(Duration::from_secs(DEFAULT_TRASH_RETENTION_SECS)),
            leave_placeholder: false,
            branch: None,
            head_oid: None,
            slot: None,
            plan: None,
            force_exdev_for_test: false,
            fail_publish_ready_for_test: false,
        }
    }
}
/// Exclusive authority to publish a detached worktree.
/// ```
/// use vibe_wt::ops_trash::DeferredStagedTrash;
/// assert!(std::mem::needs_drop::<DeferredStagedTrash>());
/// ```
#[derive(Debug)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct DeferredStagedTrash {
    preserved_outside_git: Vec<String>,
    /// Payload and optional placeholder.
    pub staged: StagedTrash,
    id: String,
    pub(crate) retain_until_ms: Option<u64>,
    lock_identity: (u64, u64, u64),
    stage_lock: TrashLockGuard,
}
impl DeferredStagedTrash {
    pub(crate) fn retain_until_epoch_secs(&self) -> Option<u64> {
        self.retain_until_ms.map(|ms| ms / 1000)
    }
    /// Complete post-eviction inventory, independent of bounded ledger storage.
    /// ```
    /// let _ = vibe_wt::ops_trash::DeferredStagedTrash::preserved_outside_git;
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
    )]
    pub fn preserved_outside_git(&self) -> &[String] {
        &self.preserved_outside_git
    }

    /// Ledger key.
    /// ```
    /// let _key = vibe_wt::ops_trash::DeferredStagedTrash::id;
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
    )]
    pub fn id(&self) -> &str {
        &self.id
    }
}
/// Stage and publish without draining.
/// ```
/// let _stage = vibe_wt::ops_trash::stage_worktree_with_options;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn stage_worktree_with_options(
    common: &Path,
    source: &Path,
    reg: &str,
    opts: &TrashStageOptions,
) -> WtResult<StagedTrash> {
    match stage(
        common,
        source,
        allocate_unique_trash_id(&trash_root(common), reg),
        opts,
        false,
    )? {
        Some(d) => Ok(d.staged),
        None => Ok(StagedTrash {
            staged_path: source.into(),
            placeholder_path: None,
            removed_in_place: true,
        }),
    }
}
/// Hold publication until Git is detached.
/// ```
/// let _stage = vibe_wt::ops_trash::stage_worktree_deferred;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn stage_worktree_deferred(
    common: &Path,
    source: &Path,
    reg: &str,
    opts: &TrashStageOptions,
) -> WtResult<DeferredStagedTrash> {
    stage(
        common,
        source,
        allocate_unique_trash_id(&trash_root(common), reg),
        opts,
        true,
    )?
    .ok_or_else(|| refused(source, "expected deferred stage"))
}
/// Validate the held lease and publish a ready record only.
/// ```
/// let _publish = vibe_wt::ops_trash::publish_staged_trash_ready;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn publish_staged_trash_ready(common: &Path, d: DeferredStagedTrash) -> WtResult<StagedTrash> {
    let p = record_path(common, &d.id);
    let lock = p.with_extension("stage.lock");
    if file_identity_nofollow(&lock)? != d.lock_identity
        || !matches!(
            open_regular(&lock, true, None)?.try_lock(),
            Err(TryLockError::WouldBlock)
        )
    {
        return Err(refused(&lock, "invalid stage lease"));
    }
    let mut r = load(&p)?;
    if r.phase != "staged"
        || !r.awaiting_git_detach
        || validate_staged_payload(common, &r)? != d.staged.staged_path
    {
        return Err(refused(&p, "not awaiting detach"));
    }
    r.phase = "ready".into();
    r.awaiting_git_detach = false;
    save_bounded_record(&p, &mut r)?;
    unlink(&lock)?;
    drop(d.stage_lock);
    Ok(d.staged)
}
pub(super) fn unlink(p: &Path) -> WtResult<()> {
    fs::remove_file(p).map_err(|e| WtError::io(p, e))
}
pub(super) fn stage_lease(p: &Path, new: bool) -> WtResult<Option<TrashLockGuard>> {
    let f = open_regular(p, true, Some(new))?;
    match f.try_lock() {
        Ok(()) => Ok(Some(TrashLockGuard(f))),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(WtError::io(p, e)),
    }
}
fn stage(
    common: &Path,
    source: &Path,
    key: String,
    opts: &TrashStageOptions,
    deferred: bool,
) -> WtResult<Option<DeferredStagedTrash>> {
    let root = trash_root(common);
    for dir in [common.join("vwt"), root.clone(), root.join("ledger")] {
        journal::dir(&dir)?;
    }
    let primary = root.join(&key);
    let p = record_path(common, id(&primary)?);
    let lock = p.with_extension("stage.lock");
    let created_at_ms = now_ms();
    let mut r = Record {
        id: key.clone(),
        source: source.into(),
        identity: dir_identity(source)?,
        phase: "staged".into(),
        record_schema: 1,
        created_at_ms,
        awaiting_git_detach: deferred,
        branch: opts.branch.clone(),
        slot: opts.slot,
        head_oid: opts.head_oid.clone(),
        retain_until_ms: opts.retention.filter(|d| !d.is_zero()).map(|d| {
            created_at_ms.saturating_add(u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        }),
        ..Default::default()
    };
    let retain_until_ms = r.retain_until_ms;
    let stage_lock = stage_lease(&lock, true)?.ok_or_else(|| refused(&lock, "busy stage"))?;
    let mut intent = false;
    let moved = (|| {
        preflight_record_budget(&p, &r)?;
        let identity = file_identity_nofollow(&lock)?;
        for path in [&p, &primary] {
            if !matches!(fs::symlink_metadata(path),Err(e) if e.kind()==io::ErrorKind::NotFound) {
                return Err(refused(path, "identifier collision"));
            }
        }
        intent = true;
        save_bounded_record(&p, &mut r)?;
        if !opts.force_exdev_for_test {
            match rename_payload(source, &primary) {
                Ok(()) => return Ok(Some((primary, identity))),
                Err(e) if is_cross_device_error(&e) => {}
                Err(e) => {
                    return Err(crate::lock_guard::mutation_error(
                        source,
                        WtError::io(source, e),
                    ));
                }
            }
        }
        if !deferred && r.retain_until_ms.is_none() {
            return Ok(None);
        }
        Ok(Some((move_sibling(common, &p, &mut r)?, identity)))
    })();
    let (staged_path, lock_identity) = match moved {
        Ok(Some(pair)) => pair,
        other => {
            if intent {
                let _ = unlink(&p);
            }
            unlink(&lock)?;
            drop(stage_lock);
            other?;
            if dir_identity(source)? != r.identity {
                return Err(refused(source, "changed worktree"));
            }
            remove_tree_nofollow(source)?;
            return Ok(None);
        }
    };
    let placeholder_path =
        (opts.leave_placeholder && fs::create_dir(source).is_ok()).then(|| source.to_owned());
    let mut preserved_outside_git = Vec::new();
    if r.retain_until_ms.is_some()
        && let Some(plan) = &opts.plan
    {
        let out = evict_confirmed_caches_in_staged_dir(&staged_path, plan);
        r.evicted_cache_dirs = out.evicted_dirs;
        r.evicted_cache_dirs_total = r.evicted_cache_dirs.len();
        r.evicted_symlinks = out.evicted_symlinks;
        r.evicted_symlinks_total = r.evicted_symlinks.len();
        r.evicted_cache_bytes = out.bytes;
        preserved_outside_git = out.preserved_outside_git;
        r.preserved_outside_git = preserved_outside_git.clone();
        r.preserved_outside_git_total = r.preserved_outside_git.len();
        r.eviction_warning = out.eviction_warning;
        save_bounded_record(&p, &mut r)?;
    }
    if !deferred {
        if opts.fail_publish_ready_for_test {
            return Err(refused(&p, "interrupted publication"));
        }
        validate_staged_payload(common, &r)?;
        r.phase = "ready".into();
        save_bounded_record(&p, &mut r)?;
        unlink(&lock)?;
    }
    Ok(Some(DeferredStagedTrash {
        preserved_outside_git,
        id: key,
        retain_until_ms,
        lock_identity,
        stage_lock,
        staged: StagedTrash {
            staged_path,
            placeholder_path,
            removed_in_place: false,
        },
    }))
}
fn move_sibling(common: &Path, p: &Path, r: &mut Record) -> WtResult<PathBuf> {
    let root = sibling_root(&r.source)?;
    journal::dir(&root)?;
    let container = root.join(&r.id);
    let owner = container.join("owner.json");
    let payload = container.join("payload");
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder
        .create(&container)
        .map_err(|e| WtError::io(&container, e))?;
    let mut created = false;
    let result = (|| {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&owner)
            .map_err(|e| WtError::io(&owner, e))?;
        created = true;
        serde_json::to_writer(&mut f, &owner_stamp(common, r)?)
            .map_err(|e| refused(&owner, e.to_string()))?;
        f.sync_all().map_err(|e| WtError::io(&owner, e))?;
        r.sibling_parent_trash = true;
        save_bounded_record(p, r)?;
        rename_payload(&r.source, &payload).map_err(|e| WtError::io(&payload, e))?;
        Ok(payload)
    })();
    if result.is_err() {
        if created {
            let _ = unlink(&owner);
        }
        let _ = fs::remove_dir(&container);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn collision_rolls_back() {
        let t = tempfile::tempdir().unwrap();
        let c = t.path().canonicalize().unwrap();
        let s = c.join("wt");
        fs::create_dir(&s).unwrap();
        let container = c.join(".vwt-trash/fixed");
        fs::create_dir_all(&container).unwrap();
        let opts = TrashStageOptions {
            force_exdev_for_test: true,
            ..Default::default()
        };
        assert!(stage(&c, &s, "fixed".into(), &opts, true).is_err());
        assert!(container.exists() && s.exists());
        assert_eq!(
            fs::read_dir(trash_root(&c).join("ledger")).unwrap().count(),
            0
        );
    }
    #[test]
    fn publication_requires_original_locked_file() {
        for replace in [true, false] {
            let t = tempfile::tempdir().unwrap();
            let c = t.path();
            let s = c.join("wt");
            fs::create_dir(&s).unwrap();
            let def = stage_worktree_deferred(c, &s, "wt", &Default::default()).unwrap();
            let p = record_path(c, def.id()).with_extension("stage.lock");
            if replace {
                fs::rename(&p, p.with_extension("old")).unwrap();
                fs::write(p, []).unwrap()
            } else {
                def.stage_lock.0.unlock().unwrap()
            }
            assert!(publish_staged_trash_ready(c, def).is_err());
        }
    }
    #[test]
    fn recovery_rechecks_after_lease() {
        let t = tempfile::tempdir().unwrap();
        let c = t.path();
        let s = c.join("wt");
        fs::create_dir(&s).unwrap();
        let def = stage_worktree_deferred(c, &s, "wt", &Default::default()).unwrap();
        let p = record_path(c, def.id());
        let mut r = load(&p).unwrap();
        r.awaiting_git_detach = false;
        save_bounded_record(&p, &mut r).unwrap();
        assert_eq!(recover_crashed_staged_trash(c, 0).unwrap(), 0);
        r.phase = "ready".into();
        r.evicted_cache_dirs_total = 43;
        save_bounded_record(&p, &mut r).unwrap();
        drop(def);
        assert!(!recover_one(c, &r.id, 0).unwrap());
        assert_eq!(load(&p).unwrap().evicted_cache_dirs_total, 43);
    }
}

#[cfg(windows)]
pub(crate) fn link_identity(f: &std::fs::File, p: &Path) -> WtResult<(u64, u64, u64)> {
    super::ledger::windows_handle(f, p, None)
}

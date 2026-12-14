specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
);
use super::*;
use crate::{
    git::RepoContext,
    lock_guard::refused,
    ops_trash::{
        WrittenFileToken, dir_identity_nofollow, file_identity_nofollow,
        read_verified_regular_nofollow, write_tracked_regular_file,
    },
};

pub(crate) fn merge_env_file_bytes(existing: Option<&[u8]>, vars: &SlotEnvVars) -> Vec<u8> {
    let generated = vars.to_env_file_contents().into_bytes();
    let Some(raw) = existing else {
        return generated;
    };
    let lines: Vec<_> = raw.split_inclusive(|&b| b == b'\n').collect();
    let keys: [&[u8]; 4] = [
        b"VWT_SLOT=",
        b"VWT_PORT_OFFSET=",
        b"COMPOSE_PROJECT_NAME=",
        b"VWT_BASE_BRANCH=",
    ];
    if let Some(i) = lines
        .windows(4)
        .position(|w| w.iter().zip(keys).all(|(line, key)| line.starts_with(key)))
    {
        return [lines[..i].concat(), generated, lines[i + 4..].concat()].concat();
    }
    let mut out = Vec::new();
    let mut custom = false;
    for line in lines {
        custom |= line.starts_with(keys[2]);
        if !line.starts_with(b"VWT_") {
            out.extend_from_slice(line)
        }
    }
    if !out.is_empty() && !out.ends_with(b"\n") {
        out.push(b'\n')
    }
    for line in generated.split_inclusive(|&b| b == b'\n') {
        if !custom || !line.starts_with(keys[2]) {
            out.extend_from_slice(line)
        }
    }
    out
}

pub(super) fn write_env_file_with_hook(
    root: &Path,
    vars: &SlotEnvVars,
    hook: impl FnOnce(),
) -> WtResult<PathBuf> {
    let parent = dir_identity_nofollow(root)?;
    let path = root.join(".env.vwt");
    let snapshot = match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(WtError::io(&path, e)),
        Ok(m) if !m.is_file() || vibe_reflink::is_symlink_or_junction(&m) => {
            return Err(WtError::SafetyGate {
                gate: "env-file-link".into(),
                path,
                reason: "expected regular .env.vwt".into(),
            });
        }
        Ok(_) => {
            let id = file_identity_nofollow(&path)?;
            Some((id, read_verified_regular_nofollow(&path, id)?))
        }
    };
    let prior = snapshot.as_ref().map(|(id, b)| (*id, b.as_slice()));
    let out = merge_env_file_bytes(prior.map(|(_, b)| b), vars);
    write_tracked_regular_file(
        root, parent, &path, prior, &out, false, &mut None, hook, false,
    )?;
    Ok(path)
}

pub(crate) fn write_restored_env_file_from_snapshot(
    root: &Path,
    parent: (u64, u64),
    snapshot: Option<&(Vec<u8>, (u64, u64, u64))>,
    vars: &SlotEnvVars,
    written: &mut Option<WrittenFileToken>,
    hook: impl FnOnce(),
    fail_sync: bool,
) -> WtResult<PathBuf> {
    if dir_identity_nofollow(root)? != parent {
        return Err(refused(root, "changed worktree"));
    }
    let path = root.join(".env.vwt");
    let prior = if let Some((bytes, id)) = snapshot {
        if !read_verified_regular_nofollow(&path, *id).is_ok_and(|cur| cur == *bytes) {
            *written = Some(Err(
                "concurrent .env.vwt modification detected after preflight".into(),
            ));
            return Err(refused(
                &path,
                "concurrent .env.vwt drift detected before env write",
            ));
        }
        Some((*id, bytes.as_slice()))
    } else {
        if !matches!(fs::symlink_metadata(&path),Err(e) if e.kind()==std::io::ErrorKind::NotFound) {
            *written = Some(Err("late foreign .env.vwt appeared after preflight".into()));
            return Err(refused(
                &path,
                "late foreign .env.vwt appeared after preflight; halting without overwriting",
            ));
        }
        None
    };
    let out = merge_env_file_bytes(prior.map(|(_, b)| b), vars);
    write_tracked_regular_file(
        root, parent, &path, prior, &out, true, written, hook, fail_sync,
    )?;
    Ok(path)
}

/// Holds the allocator lock until commit, rollback or abandonment.
/// ```
/// let _ = std::mem::size_of::<vibe_wt::slots::ExactSlotReservation>();
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct ExactSlotReservation {
    alloc: SlotAllocator,
    prior: Option<SlotState>,
    record: SlotRecord,
    _lock: LockGuard,
}
impl SlotAllocator {
    fn ensure_slot_not_quarantined(&self, path: &Path, slot: u32) -> WtResult<()> {
        if slot > 0
            && let Some(c) = self.state_path.parent().and_then(Path::parent)
            && crate::hooks::unreleased::quarantined_slots(c)?.contains(&slot)
        {
            return Err(refused(
                path,
                "slot quarantined by an unreleased resource; run `vwt resources down` first",
            ));
        }
        Ok(())
    }
    pub(crate) fn reconcile_restored(&self, path: &Path, branch: &str, slot: u32) -> WtResult<()> {
        let _lock = self.acquire_lock()?;
        self.ensure_slot_not_quarantined(path, slot)?;
        let mut state = self.load_unlocked()?;
        let path = canonicalize_with_parents(path);
        for r in &state.allocations {
            if r.slot == slot || canonicalize_with_parents(&r.path) == path {
                return if r.slot == slot && r.path == path && r.branch == branch {
                    Ok(())
                } else {
                    Err(refused(&path, "restored slot conflict"))
                };
            }
        }
        state.allocations.push(SlotRecord {
            path,
            slot,
            branch: branch.into(),
            is_primary: false,
        });
        state.allocations.sort_by_key(|r| r.slot);
        self.save_unlocked(&state)
    }
    fn checked_state(
        &self,
        repo: &RepoContext,
        path: &Path,
        slot: u32,
        owns_lease: bool,
    ) -> WtResult<SlotState> {
        self.ensure_slot_not_quarantined(path, slot)?;
        let state = self.load_unlocked()?;
        let target = canonicalize_with_parents(path);
        let live = repo.list_worktrees()?;
        if slot == 0
            || (!owns_lease && self.lock_state(&target)?.0)
            || live
                .iter()
                .any(|w| canonicalize_with_parents(&w.path) == target)
            || state
                .allocations
                .iter()
                .any(|r| r.slot == slot || canonicalize_with_parents(&r.path) == target)
        {
            return Err(refused(path, "slot or worktree path already reserved"));
        }
        Ok(state)
    }
    pub(crate) fn can_claim_exact_slot_with_lease_ownership(
        &self,
        repo: &RepoContext,
        path: &Path,
        slot: u32,
        owns_lease: bool,
    ) -> WtResult<()> {
        self.checked_state(repo, path, slot, owns_lease).map(|_| ())
    }
    /// Check a fresh inventory without writing allocator files.
    /// ```
    /// let _ = vibe_wt::SlotAllocator::can_claim_exact_slot_unlocked;
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
    )]
    pub fn can_claim_exact_slot_unlocked(
        &self,
        repo: &RepoContext,
        path: &Path,
        slot: u32,
    ) -> WtResult<()> {
        self.checked_state(repo, path, slot, false).map(|_| ())
    }
    /// Reserve one specific non-primary slot while retaining the lock.
    /// ```
    /// let _ = vibe_wt::SlotAllocator::reserve_exact_slot;
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
    )]
    pub fn reserve_exact_slot(
        &self,
        repo: &RepoContext,
        path: &Path,
        branch: &str,
        slot: u32,
        owns_lease: bool,
    ) -> WtResult<ExactSlotReservation> {
        let lock = self.acquire_lock()?;
        let prior = self.checked_state(repo, path, slot, owns_lease)?;
        let record = SlotRecord {
            path: canonicalize_with_parents(path),
            slot,
            branch: branch.into(),
            is_primary: false,
        };
        let mut state = prior.clone();
        state.allocations.push(record.clone());
        state.allocations.sort_by_key(|r| r.slot);
        self.save_unlocked(&state)?;
        Ok(ExactSlotReservation {
            alloc: self.clone(),
            prior: Some(prior),
            record,
            _lock: lock,
        })
    }
}
impl ExactSlotReservation {
    /// Inspect the reserved row.
    /// ```
    /// let _ = vibe_wt::slots::ExactSlotReservation::record;
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
    )]
    pub fn record(&self) -> &SlotRecord {
        &self.record
    }
    /// Keep the row and release the lock.
    /// ```
    /// let _ = vibe_wt::slots::ExactSlotReservation::commit;
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
    )]
    pub fn commit(mut self) {
        self.prior = None
    }
    /// Preserve the reservation for recovery on an uncertain outcome.
    /// ```
    /// let _ = vibe_wt::slots::ExactSlotReservation::disarm_on_indeterminate;
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
    )]
    pub fn disarm_on_indeterminate(mut self) {
        self.prior = None
    }
    /// Restore the locked state and propagate any save failure.
    /// ```
    /// let _ = vibe_wt::slots::ExactSlotReservation::rollback;
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
    )]
    pub fn rollback(mut self) -> WtResult<()> {
        self.undo()
    }
    fn undo(&mut self) -> WtResult<()> {
        if let Some(old) = self.prior.take() {
            self.alloc.save_unlocked(&old)?
        }
        Ok(())
    }
}
impl Drop for ExactSlotReservation {
    fn drop(&mut self) {
        let _ = self.undo();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn vars() -> SlotEnvVars {
        SlotEnvVars {
            vwt_slot: 1,
            vwt_port_offset: 100,
            compose_project_name: "test".into(),
            vwt_base_branch: "main".into(),
        }
    }
    #[test]
    fn regular_replacement_and_stanza() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        let path = root.join(".env.vwt");
        fs::write(&path, b"old").unwrap();
        assert!(
            write_env_file_with_hook(root, &vars(), || {
                fs::rename(&path, root.join("prior")).unwrap();
                fs::write(&path, b"new").unwrap()
            })
            .is_err()
        );
        assert_eq!(fs::read(path).unwrap(), b"new");
        let raw=b"#\xff\nVWT_SLOT=9\nVWT_PORT_OFFSET=900\nCOMPOSE_PROJECT_NAME=x\nVWT_BASE_BRANCH=x\nEND";
        assert_eq!(
            merge_env_file_bytes(Some(raw), &vars()),
            [
                b"#\xff\n".as_slice(),
                vars().to_env_file_contents().as_bytes(),
                b"END"
            ]
            .concat()
        );
    }
    #[cfg(unix)]
    #[test]
    fn link_swap() {
        for exists in [true, false] {
            let t = tempfile::tempdir().unwrap();
            let root = t.path();
            let path = root.join(".env.vwt");
            let outside = root.join("outside");
            fs::write(&outside, b"keep").unwrap();
            if exists {
                fs::write(&path, b"old").unwrap()
            }
            assert!(
                write_env_file_with_hook(root, &vars(), || {
                    if exists {
                        fs::remove_file(&path).unwrap()
                    }
                    std::os::unix::fs::symlink(&outside, &path).unwrap()
                })
                .is_err()
            );
            assert!(path.is_symlink());
            assert_eq!(fs::read(outside).unwrap(), b"keep");
        }
    }
    #[test]
    fn same_length_and_sync_failure() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        let path = root.join(".env.vwt");
        let parent = dir_identity_nofollow(root).unwrap();
        fs::write(&path, b"old").unwrap();
        let id = file_identity_nofollow(&path).unwrap();
        let mut token = None;
        assert!(
            write_restored_env_file_from_snapshot(
                root,
                parent,
                Some(&(b"old".to_vec(), id)),
                &vars(),
                &mut token,
                || fs::write(&path, b"Old").unwrap(),
                false
            )
            .is_err()
        );
        assert!(matches!(token, Some(Err(_))));
        assert_eq!(read_verified_regular_nofollow(&path, id).unwrap(), b"Old");
        for old in [Some((b"Old".to_vec(), id)), None] {
            if old.is_none() {
                fs::remove_file(&path).unwrap()
            }
            let mut token = None;
            assert!(
                write_restored_env_file_from_snapshot(
                    root,
                    parent,
                    old.as_ref(),
                    &vars(),
                    &mut token,
                    || {},
                    true
                )
                .is_err()
            );
            assert_eq!(
                token.unwrap().unwrap(),
                (
                    file_identity_nofollow(&path).unwrap(),
                    fs::read(&path).unwrap()
                )
            );
        }
    }

    #[test]
    fn quarantine_blocks_restored_slot_including_identical_allocation() {
        use crate::hooks::unreleased::*;
        let temp = tempfile::tempdir().unwrap();
        let common = temp.path();
        let path = common.join("wt");
        let alloc = SlotAllocator::new(common, "repo", 100);
        let entry = record_unreleased(
            common,
            UnreleasedResourceRecord {
                id: "db1".into(),
                revision_nonce: 0,
                name: "db".into(),
                repo_name: "repo".into(),
                repo_root: common.into(),
                worktree_path: path.clone(),
                branch: "feat".into(),
                target_branch: None,
                slot: Some(1),
                port_offset: Some(100),
                raw_down_template: "false".into(),
                rendered_down: Some("false".into()),
                failed_at_epoch_secs: 1,
                exit_code: Some(1),
                error_detail: "failed".into(),
            },
        )
        .unwrap();
        for allocations in [
            vec![],
            vec![SlotRecord {
                slot: 1,
                path: canonicalize_with_parents(&path),
                branch: "feat".into(),
                is_primary: false,
            }],
        ] {
            let mut state = alloc.load_unlocked().unwrap();
            state.allocations = allocations;
            alloc.save_unlocked(&state).unwrap();
            let before = std::fs::read(alloc.state_path()).unwrap();
            assert!(
                alloc
                    .reconcile_restored(&path, "feat", 1)
                    .unwrap_err()
                    .to_string()
                    .contains("quarantined")
            );
            assert_eq!(before, std::fs::read(alloc.state_path()).unwrap());
        }
        assert!(remove_unreleased_matching(common, &entry).unwrap());
        alloc.reconcile_restored(&path, "feat", 1).unwrap();
    }
}

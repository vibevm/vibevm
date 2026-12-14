//! Cooperative worktree exclusion. The lock inode outlives every holder.
#![deny(unsafe_code)]
mod owner;
use crate::WtEnv;
use std::time::Instant;
/// Maximum wait for a cooperating sync operation.
pub const OWNER_SYNC_WAIT: Duration = Duration::from_secs(15);
use crate::{
    error::{WtError, WtResult},
    git::canonicalize_with_parents,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions, TryLockError},
    io::{ErrorKind, Read},
    path::{Path, PathBuf},
    time::Duration,
};
/// Descriptive metadata; only the permanent lock proves liveness.
/// ```
/// let _ = std::mem::size_of::<vibe_wt::lease::AgentLeaseRecord>();
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct AgentLeaseRecord {
    pub pid: u32,
    pub host: String,
    pub agent: String,
    pub worktree_path: PathBuf,
    pub branch: Option<String>,
    pub acquired_at_epoch_secs: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ancestry_ticks: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boot_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid_ns_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_proof_sha256: Option<String>,
}
/// Drops the record while still holding the worktree lock.
/// ```
/// assert!(std::mem::needs_drop::<vibe_wt::lease::ActiveAgentLease>());
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct ActiveAgentLease {
    _lock: Option<File>,
    worktree_path: PathBuf,
    json_path: PathBuf,
    owner_proof: String,
}
impl Drop for ActiveAgentLease {
    fn drop(&mut self) {
        if !self.json_path.as_os_str().is_empty()
            && matches!(plain(&self.json_path, false), Ok(true))
        {
            let _ = fs::remove_file(&self.json_path);
        }
        if let Some(lock) = &self._lock {
            let _ = lock.unlock();
        }
    }
}
impl ActiveAgentLease {
    /// Transfer the existing lock and liveness record without releasing either.
    /// ```
    /// let _ = vibe_wt::lease::ActiveAgentLease::try_handoff_to_mutation_guard;
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
    )]
    pub fn try_handoff_to_mutation_guard(
        &mut self,
        git_common_dir: &Path,
    ) -> WtResult<MutationLeaseGuard> {
        owner::try_handoff_to_mutation_guard(self, git_common_dir)
    }
    /// Capability for trusted children only.
    /// ```
    /// let _ = vibe_wt::lease::ActiveAgentLease::owner_proof;
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
    )]
    pub fn owner_proof(&self) -> &str {
        &self.owner_proof
    }
    /// Release early, exactly as on scope exit.
    /// ```
    /// let _ = vibe_wt::lease::ActiveAgentLease::release;
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
    )]
    pub fn release(self) {
        drop(self)
    }
}
/// Exclusive exclusion held for the full mutation, even for an absent checkout.
/// ```
/// assert!(std::mem::needs_drop::<vibe_wt::lease::MutationLeaseGuard>());
/// ```
#[derive(Debug)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct MutationLeaseGuard {
    _op_lock: File,
    _lock: Option<File>,
    handed_off_json_path: Option<PathBuf>,
}
impl Drop for MutationLeaseGuard {
    fn drop(&mut self) {
        if let Some(p) = &self.handed_off_json_path
            && matches!(plain(p, false), Ok(true))
        {
            let _ = fs::remove_file(p);
        }
        if let Some(lock) = &self._lock {
            let _ = lock.unlock();
        }
        let _ = self._op_lock.unlock();
    }
}
fn invalid(reason: impl ToString) -> WtError {
    WtError::InvalidInput {
        field: "lease".into(),
        reason: reason.to_string(),
    }
}
fn required_dir_identity(p: &Path) -> WtResult<(u64, u64)> {
    vibe_reflink::dir_identity(p).map_err(invalid)
}
fn optional_dir_identity(p: &Path) -> WtResult<Option<(u64, u64)>> {
    match fs::symlink_metadata(p) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(WtError::io(p, e)),
        Ok(_) => required_dir_identity(p).map(Some),
    }
}
fn plain(p: &Path, dir: bool) -> WtResult<bool> {
    match fs::symlink_metadata(p) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(WtError::io(p, e)),
        Ok(m)
            if !vibe_reflink::is_symlink_or_junction(&m)
                && if dir { m.is_dir() } else { m.is_file() } =>
        {
            Ok(true)
        }
        Ok(_) => Err(invalid(format!("unexpected lease entry `{}`", p.display()))),
    }
}
fn paths(common: &Path, wt: &Path, create: bool) -> WtResult<(PathBuf, PathBuf)> {
    let base = base_path(common, wt, create, "leases")?;
    Ok((base.with_extension("lock"), base.with_extension("json")))
}
fn op_lock_path(common: &Path, wt: &Path, create: bool) -> WtResult<PathBuf> {
    Ok(base_path(common, wt, create, "lease-ops")?.with_extension("lock"))
}
fn base_path(common: &Path, wt: &Path, create: bool, kind: &str) -> WtResult<PathBuf> {
    let mut dir = common.to_owned();
    for name in ["vwt", kind] {
        dir.push(name);
        if create {
            match fs::create_dir(&dir) {
                Ok(()) => (),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => (),
                Err(e) => return Err(WtError::io(&dir, e)),
            }
        }
        plain(&dir, true)?;
    }
    let hash = format!("{:x}", Sha256::digest(wt.as_os_str().as_encoded_bytes()));
    Ok(dir.join(&hash[..16]))
}
fn open(p: &Path, create: bool) -> WtResult<File> {
    let mut opts = OpenOptions::new();
    opts.read(true).write(create).create(create);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .mode(0o600);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        opts.custom_flags(0x0020_0000);
    }
    let file = opts.open(p).map_err(|e| WtError::io(p, e))?;
    let m = file.metadata().map_err(|e| WtError::io(p, e))?;
    if !m.is_file() || vibe_reflink::is_symlink_or_junction(&m) {
        return Err(invalid("expected regular lease file"));
    }
    Ok(file)
}
fn record(p: &Path) -> WtResult<Option<AgentLeaseRecord>> {
    if !plain(p, false)? {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    open(p, false)?
        .take(1024 * 1024)
        .read_to_end(&mut bytes)
        .map_err(|e| WtError::io(p, e))?;
    serde_json::from_slice(&bytes).map(Some).map_err(invalid)
}
fn read_record_on_block_with(json: &Path, mut on_sleep: impl FnMut()) -> Option<AgentLeaseRecord> {
    let mut info = record(json).ok().flatten();
    for _ in 0..3 {
        if info.is_some() {
            break;
        }
        on_sleep();
        info = record(json).ok().flatten();
    }
    info
}
fn read_record_on_block(json: &Path) -> Option<AgentLeaseRecord> {
    read_record_on_block_with(json, || std::thread::sleep(Duration::from_millis(10)))
}
fn leased_error(
    canon: &Path,
    info: Option<AgentLeaseRecord>,
    fallback_agent: &str,
    remedy: &str,
) -> WtError {
    WtError::WorktreeLeased {
        worktree: canon.display().to_string(),
        agent: info
            .as_ref()
            .map_or_else(|| fallback_agent.into(), |r| r.agent.clone()),
        pid: info.as_ref().map_or(0, |r| r.pid),
        since: info.map_or_else(
            || "unknown".into(),
            |r| crate::display::format_lease_since(r.acquired_at_epoch_secs),
        ),
        remedy: remedy.into(),
    }
}
fn acquire(
    common: &Path,
    wt: &Path,
    remedy: &str,
    agent: bool,
    after_pre_identity: impl FnOnce(),
) -> WtResult<(File, File, PathBuf, PathBuf)> {
    let (guard, json, canon, _) =
        lock_endpoint(common, wt, remedy, agent, None, after_pre_identity)?;
    let lock = guard.1.ok_or_else(|| invalid("missing exclusive lock"))?;
    Ok((guard.0, lock, json, canon))
}
// All live paths take the operation lock first. Only sync may borrow a live holder's lease.
fn lock_endpoint(
    common: &Path,
    wt: &Path,
    remedy: &str,
    agent: bool,
    sync: Option<(&WtEnv, Duration)>,
    after_pre_identity: impl FnOnce(),
) -> WtResult<((File, Option<File>), PathBuf, PathBuf, bool)> {
    let canon = canonicalize_with_parents(wt);
    let before = if agent {
        Some(required_dir_identity(wt)?)
    } else {
        optional_dir_identity(wt)?
    };
    after_pre_identity();
    let op_path = op_lock_path(common, &canon, true)?;
    plain(&op_path, false)?;
    let (_, noncreating_json) = paths(common, &canon, false)?;
    let op = open(&op_path, true)?;
    let deadline = Instant::now()
        .checked_add(sync.map_or(Duration::ZERO, |s| s.1))
        .unwrap_or_else(Instant::now);
    loop {
        match op.try_lock() {
            Ok(()) => break,
            Err(TryLockError::Error(e)) => return Err(WtError::io(&op_path, e)),
            Err(TryLockError::WouldBlock) => {
                let info = record(&noncreating_json).ok().flatten();
                if let (Some((env, _)), Some(r)) = (sync, &info)
                    && !owner::caller_owns_lease(common, &canon, r, env)
                {
                    return Err(leased_error(&canon, info, "unknown", remedy));
                }
                if Instant::now() >= deadline {
                    return Err(leased_error(&canon, info, "vwt-mutation", remedy));
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
    let (lock, json) = paths(common, &canon, true)?;
    plain(&lock, false)?;
    plain(&json, false)?;
    let file = open(&lock, true)?;
    let exclusive = match file.try_lock() {
        Ok(()) => Some(file),
        Err(TryLockError::Error(e)) => return Err(WtError::io(&lock, e)),
        Err(TryLockError::WouldBlock) => {
            let info = read_record_on_block(&json);
            let Some((env, _)) = sync else {
                return Err(leased_error(&canon, info, "unknown", remedy));
            };
            match file.try_lock() {
                Ok(()) => Some(file),
                Err(TryLockError::Error(e)) => return Err(WtError::io(&lock, e)),
                Err(TryLockError::WouldBlock)
                    if info
                        .as_ref()
                        .is_some_and(|r| owner::caller_owns_lease(common, &canon, r, env)) =>
                {
                    None
                }
                Err(TryLockError::WouldBlock) => {
                    return Err(leased_error(&canon, info, "unknown", remedy));
                }
            }
        }
    };
    if canonicalize_with_parents(wt) != canon
        || (if agent {
            Some(required_dir_identity(wt)?)
        } else {
            optional_dir_identity(wt)?
        }) != before
    {
        return Err(invalid("worktree changed while acquiring lease; retry"));
    }
    let mut unlinked = false;
    if !agent && exclusive.is_some() && plain(&json, false)? {
        match fs::remove_file(&json) {
            Ok(()) => unlinked = true,
            Err(e) if e.kind() == ErrorKind::NotFound => (),
            Err(e) => return Err(WtError::io(&json, e)),
        }
    }
    Ok(((op, exclusive), json, canon, unlinked))
}
/// Acquire a cooperative lease before launching the agent.
/// ```
/// let _ = vibe_wt::lease::acquire_agent_lease;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn acquire_agent_lease(
    git_common_dir: &Path,
    worktree_path: &Path,
    branch: Option<&str>,
    requesting_agent: &str,
) -> WtResult<ActiveAgentLease> {
    owner::publish(
        git_common_dir,
        worktree_path,
        branch,
        requesting_agent,
        false,
    )
}
/// Launch a session whose verified Linux descendants can also sync.
/// ```
/// let _ = vibe_wt::lease::acquire_agent_session_lease;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn acquire_agent_session_lease(
    git_common_dir: &Path,
    worktree_path: &Path,
    branch: Option<&str>,
    requesting_agent: &str,
) -> WtResult<ActiveAgentLease> {
    owner::publish(
        git_common_dir,
        worktree_path,
        branch,
        requesting_agent,
        true,
    )
}
/// Serialize destructive operations with agent launch.
/// ```
/// let _ = vibe_wt::lease::acquire_mutation_lease_guard;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn acquire_mutation_lease_guard(
    git_common_dir: &Path,
    worktree_path: &Path,
    remedy: &str,
) -> WtResult<MutationLeaseGuard> {
    let (_op_lock, file, _, _) = acquire(git_common_dir, worktree_path, remedy, false, || {})?;
    Ok(MutationLeaseGuard {
        _op_lock,
        _lock: Some(file),
        handed_off_json_path: None,
    })
}
/// Serialize sync operations, accepting a verified active agent only.
/// ```
/// let _ = vibe_wt::lease::acquire_owner_serialized_lease_guard;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn acquire_owner_serialized_lease_guard(
    git_common_dir: &Path,
    worktree_path: &Path,
    env: &WtEnv,
    wait: Duration,
    remedy: &str,
) -> WtResult<MutationLeaseGuard> {
    let ((_op_lock, _lock), _, _, _) = lock_endpoint(
        git_common_dir,
        worktree_path,
        remedy,
        false,
        Some((env, wait)),
        || {},
    )?;
    Ok(MutationLeaseGuard {
        _op_lock,
        _lock,
        handed_off_json_path: None,
    })
}
/// Return the record and whether the lock is held, without creating or cleaning files.
/// ```
/// let _ = vibe_wt::lease::inspect_worktree_lease_readonly;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn inspect_worktree_lease_readonly(
    git_common_dir: &Path,
    worktree_path: &Path,
) -> WtResult<Option<(AgentLeaseRecord, bool)>> {
    inspect(git_common_dir, worktree_path, || {})
}
#[derive(Default)]
struct ObservedLease {
    record: Option<AgentLeaseRecord>,
    lease_held: bool,
    op_held: bool,
    legacy_unupgraded: bool,
}
impl ObservedLease {
    fn busy(&self) -> bool {
        self.lease_held || self.op_held || self.legacy_unupgraded
    }
}
fn observe_readonly(
    common: &Path,
    wt: &Path,
    after_initial_missing_lock: impl FnOnce(),
) -> WtResult<ObservedLease> {
    let canon = canonicalize_with_parents(wt);
    let (lock, json) = paths(common, &canon, false)?;
    let op = op_lock_path(common, &canon, false)?;
    let probe_under_op = || {
        let guard = open(&op, false)?;
        match guard.try_lock() {
            Err(TryLockError::Error(e)) => return Err(WtError::io(&op, e)),
            Err(TryLockError::WouldBlock) => {
                return Ok(ObservedLease {
                    record: record(&json)?,
                    op_held: true,
                    ..Default::default()
                });
            }
            Ok(()) => (),
        }
        let lease_held = if plain(&lock, false)? {
            let file = open(&lock, false)?;
            match file.try_lock() {
                Ok(()) => {
                    let _ = file.unlock();
                    false
                }
                Err(TryLockError::WouldBlock) => true,
                Err(TryLockError::Error(e)) => return Err(WtError::io(&lock, e)),
            }
        } else {
            false
        };
        let rec = record(&json)?;
        let _ = guard.unlock();
        Ok(ObservedLease {
            record: rec,
            lease_held,
            ..Default::default()
        })
    };
    if plain(&op, false)? {
        return probe_under_op();
    }
    let mut legacy_unupgraded = plain(&lock, false)?;
    if !legacy_unupgraded {
        after_initial_missing_lock();
        if plain(&op, false)? {
            return probe_under_op();
        }
        legacy_unupgraded = plain(&lock, false)?;
    }
    Ok(ObservedLease {
        record: record(&json)?,
        legacy_unupgraded,
        ..Default::default()
    })
}
pub(crate) fn ensure_op_lock_file_for_live(common: &Path, wt: &Path) -> WtResult<()> {
    let canon = canonicalize_with_parents(wt);
    if !plain(&op_lock_path(common, &canon, false)?, false)?
        && plain(&paths(common, &canon, false)?.0, false)?
    {
        let op = op_lock_path(common, &canon, true)?;
        plain(&op, false)?;
        drop(open(&op, true)?);
    }
    Ok(())
}
fn inspect(
    common: &Path,
    wt: &Path,
    after_initial_missing_lock: impl FnOnce(),
) -> WtResult<Option<(AgentLeaseRecord, bool)>> {
    let obs = observe_readonly(common, wt, after_initial_missing_lock)?;
    let busy = obs.busy();
    Ok(obs.record.map(|r| (r, busy)))
}
pub(crate) use owner::{
    ensure_not_foreign_leased_readonly, ensure_unleased_or_owned_readonly,
    ensure_unleased_strict_readonly, inspect_worktree_lock_state_readonly,
    reap_dead_lease_if_unlocked,
};
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn published_record_skips_retry_sleeps() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path();
        let lease = acquire_agent_lease(p, p, None, "test").unwrap();
        let json = lease.json_path.clone();
        let mut sleeps = 0;
        assert!(read_record_on_block_with(&json, || sleeps += 1).is_some());
        assert_eq!(sleeps, 0);
        drop(lease);
        assert!(read_record_on_block_with(&json, || sleeps += 1).is_none());
        assert_eq!(sleeps, 3);
    }
    #[test]
    fn observer_rechecks_lock() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path();
        let mut holder = None;
        let (_, held) = inspect(p, p, || {
            holder = Some(acquire_agent_lease(p, p, None, "test").unwrap());
        })
        .unwrap()
        .unwrap();
        assert!(held);
    }
    #[test]
    fn refuses_changed_identity() {
        for agent in [true, false] {
            let t = tempfile::tempdir().unwrap();
            let p = t.path();
            let wt = p.join("wt");
            fs::create_dir(&wt).unwrap();
            assert!(
                acquire(p, &wt, "retry", agent, || {
                    fs::rename(&wt, p.join("old")).unwrap();
                    fs::create_dir(&wt).unwrap()
                })
                .is_err()
            );
        }
    }
    #[test]
    fn refuses_new_directory() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path();
        let wt = p.join("wt");
        assert!(acquire(p, &wt, "retry", false, || fs::create_dir(&wt).unwrap()).is_err());
    }
}

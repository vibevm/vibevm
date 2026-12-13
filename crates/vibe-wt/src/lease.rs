//! Cooperative worktree exclusion. The lock inode outlives every holder.
#![deny(unsafe_code)]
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
}
/// Drops the record while still holding the worktree lock.
/// ```
/// assert!(std::mem::needs_drop::<vibe_wt::lease::ActiveAgentLease>());
/// ```
#[derive(Debug)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct ActiveAgentLease {
    _lock: File,
    json_path: PathBuf,
}
impl Drop for ActiveAgentLease {
    fn drop(&mut self) {
        if matches!(plain(&self.json_path, false), Ok(true)) {
            let _ = fs::remove_file(&self.json_path);
        }
        let _ = self._lock.unlock();
    }
}
impl ActiveAgentLease {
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
    _lock: File,
}
impl Drop for MutationLeaseGuard {
    fn drop(&mut self) {
        let _ = self._lock.unlock();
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
    let mut dir = common.to_owned();
    for name in ["vwt", "leases"] {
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
    let base = dir.join(&hash[..16]);
    Ok((base.with_extension("lock"), base.with_extension("json")))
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
fn acquire(
    common: &Path,
    wt: &Path,
    remedy: &str,
    agent: bool,
    after_pre_identity: impl FnOnce(),
) -> WtResult<(File, PathBuf, PathBuf)> {
    let canon = canonicalize_with_parents(wt);
    let before = if agent {
        Some(required_dir_identity(wt)?)
    } else {
        optional_dir_identity(wt)?
    };
    after_pre_identity();
    let (lock, json) = paths(common, &canon, true)?;
    plain(&lock, false)?;
    plain(&json, false)?;
    let file = open(&lock, true)?;
    match file.try_lock() {
        Err(TryLockError::Error(e)) => return Err(WtError::io(&lock, e)),
        Err(TryLockError::WouldBlock) => {
            let mut info = None;
            for _ in 0..3 {
                std::thread::sleep(Duration::from_millis(10));
                info = record(&json).ok().flatten();
                if info.is_some() {
                    break;
                }
            }
            return Err(WtError::WorktreeLeased {
                worktree: canon.display().to_string(),
                agent: info
                    .as_ref()
                    .map_or_else(|| "unknown".into(), |r| r.agent.clone()),
                pid: info.as_ref().map_or(0, |r| r.pid),
                since: info.map_or_else(
                    || "unknown".into(),
                    |r| r.acquired_at_epoch_secs.to_string(),
                ),
                remedy: remedy.into(),
            });
        }
        Ok(()) => (),
    }
    if canonicalize_with_parents(wt) != canon
        || (if agent {
            Some(required_dir_identity(wt)?)
        } else {
            optional_dir_identity(wt)?
        }) != before
    {
        return Err(invalid("worktree changed while acquiring lease; retry"));
    }
    if plain(&json, false)? && !agent {
        match fs::remove_file(&json) {
            Ok(()) => (),
            Err(e) if e.kind() == ErrorKind::NotFound => (),
            Err(e) => return Err(WtError::io(&json, e)),
        }
    }
    Ok((file, json, canon))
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
    let remedy = format!("run `vibe agent {requesting_agent} +child` from that worktree instead");
    let (file, json_path, canon) = acquire(git_common_dir, worktree_path, &remedy, true, || {})?;
    let r = AgentLeaseRecord {
        pid: std::process::id(),
        host: fs::read_to_string("/etc/hostname")
            .ok()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "local".into()),
        agent: requesting_agent.into(),
        worktree_path: canon,
        branch: branch.map(str::to_owned),
        acquired_at_epoch_secs: chrono::Utc::now().timestamp().max(0) as u64,
    };
    let mut tmp = tempfile::NamedTempFile::new_in(
        json_path
            .parent()
            .ok_or_else(|| invalid("missing lease directory"))?,
    )
    .map_err(|e| WtError::io(&json_path, e))?;
    serde_json::to_writer(&mut tmp, &r).map_err(invalid)?;
    tmp.persist(&json_path)
        .map_err(|e| WtError::io(&json_path, e.error))?;
    Ok(ActiveAgentLease {
        _lock: file,
        json_path,
    })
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
    let (_lock, _, _) = acquire(git_common_dir, worktree_path, remedy, false, || {})?;
    Ok(MutationLeaseGuard { _lock })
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
pub(crate) fn inspect_worktree_lock_state_readonly(
    common: &Path,
    wt: &Path,
) -> WtResult<(bool, bool)> {
    let (lock, json) = paths(common, &canonicalize_with_parents(wt), false)?;
    let present = plain(&json, false)?;
    if !plain(&lock, false)? {
        return Ok((false, present));
    }
    let file = open(&lock, false)?;
    match file.try_lock() {
        Ok(()) => {
            let _ = file.unlock();
            Ok((false, present))
        }
        Err(TryLockError::WouldBlock) => Ok((true, present)),
        Err(TryLockError::Error(e)) => Err(WtError::io(&lock, e)),
    }
}
fn inspect(
    common: &Path,
    wt: &Path,
    after_initial_missing_lock: impl FnOnce(),
) -> WtResult<Option<(AgentLeaseRecord, bool)>> {
    let (lock, json) = paths(common, &canonicalize_with_parents(wt), false)?;
    if !plain(&lock, false)? {
        after_initial_missing_lock();
        if !plain(&json, false)? {
            return Ok(None);
        }
        if !plain(&lock, false)? {
            return Ok(record(&json)?.map(|r| (r, false)));
        }
    }
    let file = open(&lock, false)?;
    let held = match file.try_lock() {
        Ok(()) => {
            let _ = file.unlock();
            false
        }
        Err(TryLockError::WouldBlock) => true,
        Err(TryLockError::Error(e)) => return Err(WtError::io(&lock, e)),
    };
    Ok(record(&json)?.map(|r| (r, held)))
}
#[cfg(test)]
mod tests {
    use super::*;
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

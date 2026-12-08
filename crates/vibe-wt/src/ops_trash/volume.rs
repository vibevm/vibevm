//! Per-user, per-volume lease shared by all repository reapers on the machine.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::*;
use crate::lock_guard::refused;
#[cfg(unix)]
#[allow(
    unsafe_code,
    reason = "get effective uid to namespace and verify ownership of the reaper lease"
)]
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "geteuid is a read-only scalar OS query without pointer arguments."
)]
fn directory() -> WtResult<PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};
    let uid = unsafe { libc::geteuid() };
    let d = Path::new("/tmp").join(format!("vwt-reaper-{uid}"));
    match fs::DirBuilder::new().mode(0o700).create(&d) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(WtError::io(&d, e)),
    };
    let m = fs::symlink_metadata(&d).map_err(|e| WtError::io(&d, e))?;
    if !m.is_dir() || m.uid() != uid || m.mode() & 0o077 != 0 {
        return Err(refused(&d, "reaper lease directory not privately owned"));
    }
    Ok(d)
}
#[cfg(not(unix))]
fn directory() -> WtResult<PathBuf> {
    let d = dirs::data_local_dir()
        .ok_or_else(|| refused(Path::new("."), "no user-local lease directory"))?
        .join("vwt-reaper");
    crate::ops_promote::journal::dir(&d)?;
    Ok(d)
}
pub(super) fn acquire(common: &Path, wait: bool) -> WtResult<Option<TrashLockGuard>> {
    let vol = vibe_reflink::volume_id(common).map_err(|e| refused(common, e.to_string()))?;
    acquire_trash_lock(
        &directory()?.join(format!("volume-{}.lock", vol.raw())),
        wait,
    )
}

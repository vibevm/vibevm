//! The lock file is permanent. Dropping its handle, not deleting it, releases the lease.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
use crate::{WtError, WtResult};
use std::{
    fs::{self, File, OpenOptions},
    io,
    path::Path,
    time::{Duration, Instant},
};

pub(super) fn check(path: &Path, directory: bool) -> WtResult<bool> {
    match fs::symlink_metadata(path) {
        Ok(m)
            if !vibe_reflink::is_symlink_or_junction(&m)
                && if directory { m.is_dir() } else { m.is_file() } =>
        {
            Ok(true)
        }
        Ok(_) => Err(WtError::io(
            path,
            io::Error::other("expected ordinary family store entry, not link or special file"),
        )),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(WtError::io(path, e)),
    }
}

pub(super) fn sync_dir(p: &Path) -> WtResult<()> {
    #[cfg(unix)]
    File::open(p)
        .and_then(|f| f.sync_all())
        .map_err(|e| WtError::io(p, e))?;
    #[cfg(not(unix))]
    let _ = p;
    Ok(())
}

pub(super) fn acquire(common: &Path, deadline: Instant) -> WtResult<File> {
    let dir = common.join("vwt");
    if !check(&dir, true)? {
        match fs::create_dir(&dir) {
            Ok(()) => sync_dir(common)?,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
            Err(e) => return Err(WtError::io(&dir, e)),
        }
        check(&dir, true)?;
    }
    let path = dir.join("family.lock");
    check(&path, false)?;
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x0020_0000); // FILE_FLAG_OPEN_REPARSE_POINT
    }
    let f = options.open(&path).map_err(|e| WtError::io(&path, e))?;
    let m = f.metadata().map_err(|e| WtError::io(&path, e))?;
    if !m.is_file() || vibe_reflink::is_symlink_or_junction(&m) {
        return Err(super::invalid("family.lock is not an ordinary file"));
    }
    let mut ms = 10;
    loop {
        match f.try_lock() {
            Ok(()) => return Ok(f),
            Err(fs::TryLockError::Error(e)) => return Err(WtError::io(&path, e)),
            Err(fs::TryLockError::WouldBlock) => {
                let left = deadline.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    return Err(WtError::io(
                        &path,
                        io::Error::new(
                            io::ErrorKind::WouldBlock,
                            "family lock contention: timed out",
                        ),
                    ));
                }
                std::thread::sleep(left.min(Duration::from_millis(ms)));
                ms = (ms * 2).min(100);
            }
        }
    }
}

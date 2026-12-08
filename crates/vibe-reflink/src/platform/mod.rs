//! OS-specific copy-on-write reflink, symlink, and directory-junction primitives.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS");

use std::fs;
use std::io;
use std::path::Path;

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
mod fallback;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
mod priority;
#[cfg(windows)]
mod windows;
pub(crate) use priority::with_background_io;

/// Directory probe is independent of cached per-file capability.
pub(crate) fn try_clone_dir(src: &Path, dst: &Path) -> CloneOutcome {
    #[cfg(target_os = "macos")]
    {
        macos::clonefile_entry(src, dst)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (src, dst);
        CloneOutcome::Unsupported(String::new())
    }
}

/// Outcome of a single-file CoW reflink attempt.
pub(crate) enum CloneOutcome {
    /// File extents were cloned via OS CoW primitive.
    Cloned,
    /// Volume, filesystem, or kernel does not support CoW reflink; caller may fall back.
    Unsupported(String),
    /// Non-fallback I/O failure occurred.
    Error(io::Error),
}

#[cfg(windows)]
pub(crate) use windows::{reflink_file, volume_cluster_size, volume_root};

/// Attempt a platform-native CoW reflink from `src` to `dst` (`dst` must not exist).
#[cfg(not(windows))]
pub(crate) fn reflink_file(
    src: &Path,
    dst: &Path,
    src_meta: &fs::Metadata,
    preserve_mtime: bool,
) -> CloneOutcome {
    #[cfg(target_os = "linux")]
    {
        linux::reflink_file(src, dst, src_meta, preserve_mtime)
    }
    #[cfg(target_os = "macos")]
    {
        macos::reflink_file(src, dst, src_meta, preserve_mtime)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    {
        fallback::reflink_file(src, dst, src_meta, preserve_mtime)
    }
}

/// Create a cross-OS directory link: a POSIX symlink on Unix or an unprivileged
/// NTFS directory junction on Windows.
pub(crate) fn create_dir_junction_os(link: &Path, target: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link)
    }
    #[cfg(windows)]
    {
        windows::create_junction(link, target)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (link, target);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "directory junctions are not supported on this platform",
        ))
    }
}

/// Create a symlink at `link` pointing to `target`.
pub(crate) fn create_symlink_os(link: &Path, target: &Path, target_is_dir: bool) -> io::Result<()> {
    #[cfg(unix)]
    {
        let _ = target_is_dir;
        std::os::unix::fs::symlink(target, link)
    }
    #[cfg(windows)]
    {
        if target_is_dir {
            std::os::windows::fs::symlink_dir(target, link)
        } else {
            std::os::windows::fs::symlink_file(target, link)
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (link, target, target_is_dir);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "symlinks are not supported on this platform",
        ))
    }
}

/// Return `true` when `err` indicates a cross-volume / cross-device link failure.
pub(crate) fn is_cross_device_error(err: &io::Error) -> bool {
    if err.kind() == io::ErrorKind::CrossesDevices {
        return true;
    }
    #[cfg(unix)]
    {
        // POSIX EXDEV is 18 on Linux and macOS.
        err.raw_os_error() == Some(18)
    }
    #[cfg(windows)]
    {
        // ERROR_NOT_SAME_DEVICE = 17
        err.raw_os_error() == Some(17)
    }
    #[cfg(not(any(unix, windows)))]
    {
        false
    }
}

/// Apply optional `mtime` and source permissions onto an open destination file.
pub(crate) fn apply_file_metadata(
    dst_file: &fs::File,
    src_meta: &fs::Metadata,
    preserve_mtime: bool,
) -> io::Result<()> {
    if preserve_mtime && let Ok(mtime) = src_meta.modified() {
        dst_file.set_modified(mtime)?;
    }
    dst_file.set_permissions(src_meta.permissions())?;
    Ok(())
}

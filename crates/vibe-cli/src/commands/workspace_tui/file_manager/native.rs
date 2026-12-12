//! Atomic publication: never substitute an overwrite-capable ordinary rename.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use anyhow::{Context, Result};
use std::path::Path;

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "Unix requires a descriptor-relative no-replace syscall for both files and directories; the audited safe transaction supports only directories on Linux and no native rename on macOS. Both parent handles and component strings remain borrowed across this single syscall."
)]
pub(super) fn publish(source: &Path, target: &Path) -> Result<()> {
    use std::{
        ffi::CString,
        fs::OpenOptions,
        os::{
            fd::AsRawFd,
            unix::{ffi::OsStrExt, fs::OpenOptionsExt},
        },
    };
    let parts = |path: &Path| -> Result<_> {
        let dir = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
            .open(path.parent().context("missing directory")?)?;
        let name = CString::new(path.file_name().context("missing filename")?.as_bytes())?;
        Ok((dir, name))
    };
    let (src, from) = parts(source)?;
    let (dst, to) = parts(target)?;
    #[allow(
        unsafe_code,
        reason = "Atomic no-replace kernel primitive between retained parent descriptors; std::fs::rename clobbers"
    )]
    // SAFETY: both descriptors and single-component NUL-terminated strings outlive the syscall.
    let result = unsafe {
        #[cfg(target_os = "linux")]
        {
            libc::syscall(
                libc::SYS_renameat2,
                src.as_raw_fd(),
                from.as_ptr(),
                dst.as_raw_fd(),
                to.as_ptr(),
                libc::RENAME_NOREPLACE,
            )
        }
        #[cfg(target_os = "macos")]
        {
            libc::renameatx_np(
                src.as_raw_fd(),
                from.as_ptr(),
                dst.as_raw_fd(),
                to.as_ptr(),
                libc::RENAME_EXCL,
            )
        }
    };
    if result != 0 {
        return Err(std::io::Error::last_os_error())
            .context("no-replace rename refused; source not moved");
    }
    Ok(())
}
#[cfg(windows)]
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "Windows MoveFileExW with zero flags moves the leaf without replacing or cross-volume copying, including reparse-point leaves which the transaction API cannot admit. Retain every parent without delete sharing across the call."
)]
pub(super) fn publish(source: &Path, target: &Path) -> Result<()> {
    use std::{
        fs::OpenOptions,
        os::windows::{ffi::OsStrExt, fs::OpenOptionsExt},
    };
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ,
        FILE_SHARE_WRITE, MoveFileExW,
    };
    let mut pins = Vec::new();
    let mut pinned_name = |path: &Path| -> Result<Vec<u16>> {
        let parent = path.parent().context("missing directory")?.canonicalize()?;
        let mut ancestors = parent.ancestors().collect::<Vec<_>>();
        ancestors.reverse();
        for dir in ancestors {
            let held = OpenOptions::new()
                .read(true)
                .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
                .open(dir)?;
            let m = held.metadata()?;
            anyhow::ensure!(
                m.is_dir() && !vibe_reflink::is_symlink_or_junction(&m),
                "parent is a reparse point"
            );
            pins.push(held);
        }
        let mut name: Vec<u16> = parent
            .join(path.file_name().context("missing leaf")?)
            .as_os_str()
            .encode_wide()
            .collect();
        anyhow::ensure!(!name.contains(&0), "NUL in path");
        name.push(0);
        Ok(name)
    };
    let from = pinned_name(source)?;
    let to = pinned_name(target)?;
    #[allow(
        unsafe_code,
        reason = "Only borrow live NUL-terminated UTF-16 paths while their directory chains deny delete sharing"
    )]
    // SAFETY: both UTF-16 buffers remain valid for the call. Zero flags forbid overwrite and volume copying.
    let moved = unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0) };
    if moved == 0 {
        return Err(std::io::Error::last_os_error()).context("no-replace rename refused");
    }
    Ok(())
}
#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
pub(super) fn publish(_: &Path, _: &Path) -> Result<()> {
    anyhow::bail!("No atomic no-replace primitive on this platform")
}

pub(super) fn is_cross_device_error(err: &anyhow::Error) -> bool {
    #[cfg(unix)]
    let code = libc::EXDEV;
    #[cfg(not(unix))]
    let code = 17;
    err.chain()
        .find_map(|e| e.downcast_ref::<std::io::Error>())
        .and_then(|e| e.raw_os_error())
        == Some(code)
}
pub(super) fn replace_leaf(src: &Path, dst: &Path) -> Result<()> {
    for p in [src, dst] {
        super::ops_guard::parents(p)?;
        let m = p.symlink_metadata()?;
        anyhow::ensure!(
            m.is_file() || vibe_reflink::is_symlink_or_junction(&m),
            "Not a leaf"
        );
    }
    // std uses MoveFileExW with MOVEFILE_REPLACE_EXISTING on Windows.
    Ok(std::fs::rename(src, dst)?)
}

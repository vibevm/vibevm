//! macOS APFS CoW reflink via `libc::clonefile(..., CLONE_NOFOLLOW)`.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW");

use std::ffi::CString;
use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use super::CloneOutcome;

/// `CLONE_NOFOLLOW` from `<sys/clonefile.h>` on Darwin.
const CLONE_NOFOLLOW: u32 = 0x0001;

/// Attempt an APFS `clonefile(2)` CoW clone from `src` to `dst`.
pub(crate) fn reflink_file(
    src: &Path,
    dst: &Path,
    src_meta: &fs::Metadata,
    preserve_mtime: bool,
) -> CloneOutcome {
    match clonefile_entry(src, dst) {
        CloneOutcome::Cloned => {
            if preserve_mtime
                && let Ok(mtime) = src_meta.modified()
                && let Ok(file) = fs::OpenOptions::new().write(true).open(dst)
            {
                let _ = file.set_modified(mtime);
            }
            CloneOutcome::Cloned
        }
        other => other,
    }
}

/// Clone a file or directory using macOS `clonefile(src, dst, CLONE_NOFOLLOW)`.
pub(crate) fn clonefile_entry(src: &Path, dst: &Path) -> CloneOutcome {
    let src_c = match CString::new(src.as_os_str().as_bytes()) {
        Ok(c) => c,
        Err(err) => {
            return CloneOutcome::Error(io::Error::new(io::ErrorKind::InvalidInput, err));
        }
    };
    let dst_c = match CString::new(dst.as_os_str().as_bytes()) {
        Ok(c) => c,
        Err(err) => {
            return CloneOutcome::Error(io::Error::new(io::ErrorKind::InvalidInput, err));
        }
    };

    let rc = clonefile_syscall(&src_c, &dst_c);
    if rc == 0 {
        return CloneOutcome::Cloned;
    }

    let err = io::Error::last_os_error();
    if is_fallback_os_error(err.raw_os_error()) {
        CloneOutcome::Unsupported(err.to_string())
    } else {
        CloneOutcome::Error(err)
    }
}

#[allow(unsafe_code)]
#[specmark::spec(
    deviates = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW",
    reason = "libc::clonefile FFI syscall for APFS CoW reflink"
)]
fn clonefile_syscall(src: &CString, dst: &CString) -> libc::c_int {
    // SAFETY: `src` and `dst` are valid NUL-terminated C strings live for the
    // duration of the synchronous `clonefile(2)` syscall.
    unsafe { libc::clonefile(src.as_ptr(), dst.as_ptr(), CLONE_NOFOLLOW) }
}

fn is_fallback_os_error(code: Option<i32>) -> bool {
    matches!(
        code,
        Some(
            libc::ENOTSUP
                | libc::EOPNOTSUPP
                | libc::EXDEV
                | libc::EINVAL
                | libc::ENOSYS
                | libc::EPERM
        )
    )
}

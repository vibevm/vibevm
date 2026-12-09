//! Safe Linux CoW reflink via `rustix::fs::ioctl_ficlone` (zero `unsafe`).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS");

use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::Path;

use rustix::io::Errno;

use super::{CloneOutcome, apply_file_metadata};

/// Attempt a Linux `FICLONE` ioctl from `src` to a freshly created `dst`.
///
/// Falls back cleanly on `EOPNOTSUPP`, `ENOTSUP`, `EXDEV`, `EINVAL`, `ENOSYS`,
/// and `EPERM` (e.g. restricted container/FUSE/mount policies).
pub(crate) fn reflink_file(
    src: &Path,
    dst: &Path,
    src_meta: &fs::Metadata,
    preserve_mtime: bool,
) -> CloneOutcome {
    let src_file = match File::open(src) {
        Ok(file) => file,
        Err(err) => return CloneOutcome::Error(err),
    };
    let dst_file = match OpenOptions::new().write(true).create_new(true).open(dst) {
        Ok(file) => file,
        Err(err) => return CloneOutcome::Error(err),
    };

    // Keep this strict on OpenZFS too: copy_file_range can succeed by copying
    // bytes when feature@block_cloning is disabled. That is not a reflink.
    match rustix::fs::ioctl_ficlone(&dst_file, &src_file) {
        Ok(()) => {
            if let Err(err) = apply_file_metadata(&dst_file, src_meta, preserve_mtime) {
                drop(dst_file);
                let _ = fs::remove_file(dst);
                return CloneOutcome::Error(err);
            }
            CloneOutcome::Cloned
        }
        Err(errno) => {
            drop(dst_file);
            let _ = fs::remove_file(dst);
            if is_fallback_errno(errno) {
                CloneOutcome::Unsupported(errno.to_string())
            } else {
                CloneOutcome::Error(io::Error::from(errno))
            }
        }
    }
}

fn is_fallback_errno(errno: Errno) -> bool {
    errno == Errno::OPNOTSUPP
        || errno == Errno::NOTSUP
        || errno == Errno::XDEV
        || errno == Errno::INVAL
        || errno == Errno::NOSYS
        || errno == Errno::PERM
}

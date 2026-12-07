//! macOS APFS CoW reflink via `libc::clonefile(..., CLONE_NOFOLLOW)`.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS");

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
    deviates = "spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS",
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        CapabilityCache, CopyProgress, LinkOptions, ProgressSink, TreeCoverage, TreeRun,
        link_tree_with,
    };
    #[derive(Default)]
    struct Log(std::sync::Mutex<Vec<CopyProgress>>);
    impl ProgressSink for Log {
        fn update(&self, p: CopyProgress) {
            self.0.lock().unwrap().push(p);
        }
    }
    #[test]
    fn opaque_clone_does_not_invent_inventory() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src");
        fs::create_dir(&src).unwrap();
        fs::write(src.join("payload"), b"hi").unwrap();
        // Only assert the fast path on a volume which accepts the native directory syscall.
        let probe = tmp.path().join("probe");
        if !matches!(clonefile_entry(&src, &probe), CloneOutcome::Cloned) {
            return;
        }
        let dst = tmp.path().join("parent/dst");
        let log = Log::default();
        let run = TreeRun {
            progress: Some(&log),
            ..TreeRun::default()
        };
        let cache = CapabilityCache::default();
        let summary = link_tree_with(&src, &dst, LinkOptions::default(), &cache, &run).unwrap();
        assert_eq!(summary.coverage, TreeCoverage::OpaqueSubtrees);
        assert_eq!(summary.cloned_trees, 1);
        assert_eq!(summary.known, Default::default());
        assert!(cache.is_empty());
        let snapshots = log.0.into_inner().unwrap();
        let p = snapshots.last().unwrap();
        assert_eq!(
            (p.cloned_trees, p.files_total, p.bytes_total),
            (1, None, None)
        );
        assert_eq!(fs::read(dst.join("payload")).unwrap(), b"hi");
        let legacy = crate::link_tree(
            &src,
            &tmp.path().join("legacy"),
            LinkOptions::default(),
            &cache,
        )
        .unwrap();
        assert_eq!(legacy.files, 1);
    }
}

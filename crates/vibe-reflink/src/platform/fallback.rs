//! Fallback stub for platforms without a native CoW reflink syscall.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW");

use std::fs;
use std::path::Path;

use super::CloneOutcome;

pub(crate) fn reflink_file(
    _src: &Path,
    _dst: &Path,
    _src_meta: &fs::Metadata,
    _preserve_mtime: bool,
) -> CloneOutcome {
    CloneOutcome::Unsupported("CoW reflink is not implemented on this platform".to_owned())
}

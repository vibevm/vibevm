//! Cross-OS 5-mode linking, copy-on-write reflink, NTFS junction, and volume engine.
//!
//! `vibe-reflink` provides five explicit materialization strategies
//! (`auto`, `reflink`, `hardlink`, `copy`, `symlink`), volume-pair capability
//! caching, cross-OS directory junctions, and symlink-escape-safe tree copying.

#![deny(unsafe_code)]

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS");

mod cache;
mod copy_job;
mod error;
mod mode;
mod ops;
mod path_guard;
mod platform;
mod pool;
mod probe;
mod progress;
mod run;
mod tree;
mod volume;

pub use cache::CapabilityCache;
pub use error::LinkError;
pub use mode::{CopyStats, LinkMode, LinkOptions};
pub use ops::{create_dir_junction, link_file};
pub use path_guard::ensure_path_within_root;
pub use probe::{filesystem_name, probe_reflink_support};
pub use run::{CopyProgress, ProgressSink, TreeCoverage, TreeRun, TreeSummary};
pub use tree::{link_tree, link_tree_with};
pub use volume::{VolumeId, dir_identity, same_volume, volume_id};

/// Classify no-follow metadata: `true` means opaque; do not traverse the entry.
/// On Windows this includes *all* reparse points, not just known junctions.
///
/// ```
/// # fn main() -> std::io::Result<()> {
/// let dir = tempfile::tempdir()?;
/// assert!(!vibe_reflink::is_symlink_or_junction(&std::fs::symlink_metadata(dir.path())?));
/// # Ok(()) }
/// ```
#[must_use]
pub fn is_symlink_or_junction(meta: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        meta.file_type().is_symlink() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}

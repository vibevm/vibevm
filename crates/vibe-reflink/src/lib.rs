//! Cross-OS 5-mode linking, copy-on-write reflink, NTFS junction, and volume engine.
//!
//! `vibe-reflink` provides five explicit materialization strategies
//! (`auto`, `reflink`, `hardlink`, `copy`, `symlink`), volume-pair capability
//! caching, cross-OS directory junctions, and symlink-escape-safe tree copying.

#![deny(unsafe_code)]

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW");

mod cache;
mod error;
mod mode;
mod ops;
mod path_guard;
mod platform;
mod tree;
mod volume;

pub use cache::CapabilityCache;
pub use error::LinkError;
pub use mode::{CopyStats, LinkMode, LinkOptions};
pub use ops::{create_dir_junction, link_file};
pub use path_guard::ensure_path_within_root;
pub use tree::link_tree;
pub use volume::{VolumeId, same_volume, volume_id};

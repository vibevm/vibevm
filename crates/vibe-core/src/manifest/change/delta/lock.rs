specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-CAS");

use cap_fs_ext::{FollowSymlinks, OpenOptionsFollowExt};
use cap_std::fs::OpenOptions;
use std::io;

/// Exclusive writer slot relative to the native change directory.
pub const DELTA_LOCK: &str = "delta.lock";

/// Acquire the per-change writer slot through the caller's held directory.
/// ```
/// use vibe_core::manifest::change::{acquire_delta_lock, DELTA_LOCK};
/// let slot = acquire_delta_lock(|name, _| Ok(name.to_owned())).unwrap();
/// assert_eq!(slot, DELTA_LOCK);
/// ```
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-CAS")]
pub fn acquire_delta_lock<G>(
    create_new: impl FnOnce(&str, &OpenOptions) -> io::Result<G>,
) -> io::Result<G> {
    let mut options = OpenOptions::new();
    create_new(
        DELTA_LOCK,
        options
            .write(true)
            .create_new(true)
            .follow(FollowSymlinks::No),
    )
}

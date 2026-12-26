#![deny(unsafe_code)]
//! Disposable repository-local observations. A failed read or write never affects Git state.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
mod facts;
mod keys;
pub mod observations;
pub use facts::git_fact;
mod snapshot;
mod store;
pub use keys::Family;
pub(crate) use keys::{digest, identity};
pub use snapshot::{HookIndex, Snapshot};
pub use store::Cache;
pub(crate) use store::bounded;
pub(crate) fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

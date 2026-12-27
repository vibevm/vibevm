#![deny(unsafe_code)]
//! Local profile authority. Keep the profile lease until every write has drained.
mod recovery;
pub mod store;
pub use recovery::{Action, Backup, RecoveryOutcome, RecoveryPlan};
use std::{fs, io, path::Path};
pub(crate) use vibe_mux::private;
fn sync_dir(_path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    fs::File::open(_path)?.sync_all()?;
    Ok(())
}
fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
fn digest(data: impl AsRef<[u8]>) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(data))
}
pub mod activity;
pub mod cache;
pub mod catalog;
pub mod events;
pub mod rpc;
pub mod topology;
pub mod transport;
pub(crate) mod w5;
pub mod w9_w10;
pub mod writer;

#![deny(unsafe_code)]
//! Local profile authority. Keep the profile lease until every write has drained.
mod recovery;
pub mod store;
pub use recovery::{Action, Backup, RecoveryPlan};
use std::{
    fs, io,
    path::{Component, Path},
};
pub(crate) fn private(dir: &Path) -> io::Result<()> {
    if !dir.is_absolute() || dir.components().any(|c| c == Component::ParentDir) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    for p in dir.ancestors() {
        match p.symlink_metadata() {
            Ok(m) if !m.is_dir() => return Err(io::ErrorKind::PermissionDenied.into()),
            Ok(_) => (),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e),
        }
    }
    let mut b = fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        b.mode(0o700);
    }
    b.create(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let m = dir.symlink_metadata()?;
        if m.uid() != nix::unistd::geteuid().as_raw() || m.mode() & 0o077 != 0 {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
    }
    Ok(())
}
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
pub mod writer;

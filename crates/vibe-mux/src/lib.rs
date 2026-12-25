#![deny(unsafe_code)]
pub mod bus;
pub mod clipboard;
pub mod daemon;
pub mod ipc;
pub mod layout;
pub mod links;
pub mod model;
pub mod panes;
pub mod protocol;
pub mod search;
pub mod server;
pub mod term;
pub mod wm;
pub use ipc::MuxPaths;
use std::{
    fs, io,
    path::{Component, Path},
};
pub fn private(dir: &Path) -> io::Result<()> {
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
pub fn nonce() -> io::Result<String> {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).map_err(|_| io::Error::other("entropy unavailable"))?;
    Ok(b.iter().map(|v| format!("{v:02x}")).collect())
}

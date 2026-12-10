//! Use handle metadata, not a path stat, for ownership, permissions and kind.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use super::invalid;
use std::{
    fs::{DirBuilder, File, OpenOptions},
    io,
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::Path,
};
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "unsafe-gate: geteuid has no arguments, memory or lifetime preconditions"
)]
#[allow(unsafe_code)]
pub(super) fn uid() -> u32 {
    unsafe { libc::geteuid() }
}
pub(super) fn mkdir(path: &Path) -> io::Result<()> {
    DirBuilder::new().mode(0o700).create(path)
}
pub(super) fn directory(path: &Path, private: bool) -> io::Result<()> {
    let f = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY | libc::O_CLOEXEC)
        .open(path)?;
    let m = f.metadata()?;
    if private && (m.uid() != uid() || m.mode() & 0o077 != 0) {
        return Err(invalid());
    }
    // Only the owner or root may replace the next component. A root-owned sticky /tmp is safe.
    if ![0, uid()].contains(&m.uid()) || m.mode() & 0o022 != 0 && m.mode() & 0o1000 == 0 {
        return Err(invalid());
    }
    Ok(())
}
pub(super) fn file(path: &Path, private: bool, new: bool) -> io::Result<File> {
    let f = OpenOptions::new()
        .read(true)
        .write(new)
        .create_new(new)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK)
        .open(path)?;
    let m = f.metadata()?;
    if !m.is_file() || private && (m.uid() != uid() || m.mode() & 0o077 != 0 || m.nlink() != 1) {
        return Err(invalid());
    }
    Ok(f)
}

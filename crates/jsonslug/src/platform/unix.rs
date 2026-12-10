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
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "unsafe-gate: getegid has no arguments, memory or lifetime preconditions"
)]
#[allow(unsafe_code)]
pub(super) fn gid() -> u32 {
    unsafe { libc::getegid() }
}
pub(super) fn safe_non_private_mode(m: &std::fs::Metadata) -> bool {
    let u = uid();
    let g = gid();
    let sticky_root = m.is_dir() && m.uid() == 0 && m.mode() & 0o1000 != 0;
    let world_ok = m.mode() & 0o002 == 0 || sticky_root;
    let group_ok = m.mode() & 0o020 == 0 || sticky_root || (m.uid() == u && m.gid() == g);
    [0, u].contains(&m.uid()) && world_ok && group_ok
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
    // Only the owner or root may replace the next component. User-private-group 0775 and root-owned sticky /tmp are safe.
    if !safe_non_private_mode(&m) {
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

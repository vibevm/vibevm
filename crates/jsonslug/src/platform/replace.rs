//! Atomic publication through an exclusive file in the destination directory.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use crate::Result;
use std::{
    io::{self, Write},
    path::Path,
};
/// Replace a private regular file, never following an existing link.
/// ```
/// # fn example() -> Result<(), Box<dyn std::error::Error>> {
/// let mut builder = tempfile::Builder::new();
/// #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; builder.permissions(std::fs::Permissions::from_mode(0o700)); }
/// let root = builder.tempdir()?;
/// let path = root.path().join("private").join("document");
/// jsonslug::replace_private(&path, b"{}")?;
/// assert_eq!(std::fs::read(path)?, b"{}");
/// # Ok(()) } example().unwrap();
/// ```
pub fn replace_private(path: &Path, bytes: &[u8]) -> Result<()> {
    super::parents(path, true)?;
    super::existing(path, true)?;
    let parent = path.parent().ok_or_else(super::invalid)?;
    let nonce = getrandom::u64()
        .map_err(|_| io::Error::other("temporary filename randomness unavailable"))?;
    let tmp = parent.join(format!(".jsonslug-{nonce:016x}.tmp"));
    let mut f = super::os::file(&tmp, true, true)?;
    let result = (|| {
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(tmp);
    }
    Ok(result?)
}

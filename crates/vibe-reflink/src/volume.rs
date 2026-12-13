//! Cross-OS filesystem volume identity detection.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS");

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::LinkError;

/// Identify an ordinary directory by volume and file number without following a final link.
/// ```
/// let d = tempfile::tempdir().unwrap();
/// assert!(vibe_reflink::dir_identity(d.path()).is_ok());
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn dir_identity(path: &Path) -> Result<(u64, u64), LinkError> {
    let check = |m: &fs::Metadata| {
        if !m.is_dir() || crate::is_symlink_or_junction(m) {
            return Err(LinkError::io(
                path,
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "expected an ordinary non-symlink directory",
                ),
            ));
        }
        Ok(())
    };
    let m = fs::symlink_metadata(path).map_err(|err| LinkError::io(path, err))?;
    check(&m)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Ok((m.dev(), m.ino()))
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        let file = fs::OpenOptions::new()
            .read(true)
            .custom_flags(0x0200_0000 | 0x0020_0000)
            .open(path)
            .map_err(|err| LinkError::io(path, err))?;
        let fm = file.metadata().map_err(|err| LinkError::io(path, err))?;
        check(&fm)?;
        let info = winapi_util::file::information(&file).map_err(|err| LinkError::io(path, err))?;
        Ok((info.volume_serial_number(), info.file_index()))
    }
    #[cfg(not(any(unix, windows)))]
    {
        Err(LinkError::UnsupportedPlatform {
            operation: "dir_identity",
        })
    }
}

/// Opaque identifier of the filesystem volume holding a path.
///
/// On Unix this wraps `st_dev`; on Windows this wraps the volume serial number
/// obtained via `GetFileInformationByHandle`.
///
/// ```
/// use vibe_reflink::VolumeId;
///
/// let id = VolumeId::from_raw(42);
/// assert_eq!(id.raw(), 42);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS"
)]
pub struct VolumeId(u64);

impl VolumeId {
    /// Construct a [`VolumeId`] from a raw platform volume identifier.
    ///
    /// ```
    /// use vibe_reflink::VolumeId;
    ///
    /// let id = VolumeId::from_raw(7);
    /// assert_eq!(id.raw(), 7);
    /// ```
    #[must_use]
    pub const fn from_raw(raw: u64) -> Self {
        Self(raw)
    }

    /// Return the underlying raw platform volume identifier.
    ///
    /// ```
    /// use vibe_reflink::VolumeId;
    ///
    /// assert_eq!(VolumeId::from_raw(99).raw(), 99);
    /// ```
    #[must_use]
    pub const fn raw(self) -> u64 {
        self.0
    }
}

/// Resolve the [`VolumeId`] for `path`, falling back to the nearest existing
/// ancestor when `path` has not been created yet.
///
/// ```
/// use vibe_reflink::volume_id;
///
/// let dir = tempfile::tempdir().unwrap();
/// let vol_dir = volume_id(dir.path()).unwrap();
/// let vol_future = volume_id(&dir.path().join("not-created-yet/file.txt")).unwrap();
/// assert_eq!(vol_dir, vol_future);
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS"
)]
pub fn volume_id(path: &Path) -> Result<VolumeId, LinkError> {
    let existing = nearest_existing_path(path)?;
    volume_id_of_existing(&existing)
}

/// Return `true` when `a` and `b` reside on the same filesystem volume.
///
/// ```
/// use vibe_reflink::same_volume;
///
/// let dir = tempfile::tempdir().unwrap();
/// let a = dir.path().join("a.txt");
/// let b = dir.path().join("nested/b.txt");
/// std::fs::write(&a, b"hello").unwrap();
/// assert!(same_volume(&a, &b).unwrap());
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS"
)]
pub fn same_volume(a: &Path, b: &Path) -> Result<bool, LinkError> {
    Ok(volume_id(a)? == volume_id(b)?)
}

fn nearest_existing_path(path: &Path) -> Result<PathBuf, LinkError> {
    let mut cur = Some(path);
    while let Some(candidate) = cur {
        if candidate.as_os_str().is_empty() {
            break;
        }
        match fs::metadata(candidate) {
            Ok(_) => return Ok(candidate.to_path_buf()),
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                // Handle a dangling symlink directly at the leaf if present.
                if candidate == path && fs::symlink_metadata(candidate).is_ok() {
                    if let Some(parent) = candidate.parent()
                        && !parent.as_os_str().is_empty()
                        && fs::metadata(parent).is_ok()
                    {
                        return Ok(parent.to_path_buf());
                    }
                    return Ok(candidate.to_path_buf());
                }
                cur = candidate.parent();
            }
            Err(err) => return Err(LinkError::io(candidate, err)),
        }
    }
    // Relative path with no existing ancestor prefix -> fall back to current dir "."
    if path.is_relative() && fs::metadata(Path::new(".")).is_ok() {
        return Ok(PathBuf::from("."));
    }
    Err(LinkError::io(
        path,
        io::Error::new(
            io::ErrorKind::NotFound,
            "no existing ancestor found while resolving volume id",
        ),
    ))
}

#[cfg(unix)]
fn volume_id_of_existing(path: &Path) -> Result<VolumeId, LinkError> {
    use std::os::unix::fs::MetadataExt;
    let meta = fs::metadata(path)
        .or_else(|_| fs::symlink_metadata(path))
        .map_err(|err| LinkError::io(path, err))?;
    Ok(VolumeId(meta.dev()))
}

#[cfg(windows)]
fn volume_id_of_existing(path: &Path) -> Result<VolumeId, LinkError> {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)
        .map_err(|err| LinkError::io(path, err))?;
    let info = winapi_util::file::information(&file).map_err(|err| LinkError::io(path, err))?;
    Ok(VolumeId(info.volume_serial_number()))
}

#[cfg(not(any(unix, windows)))]
fn volume_id_of_existing(_path: &Path) -> Result<VolumeId, LinkError> {
    Err(LinkError::UnsupportedPlatform {
        operation: "volume_id",
    })
}

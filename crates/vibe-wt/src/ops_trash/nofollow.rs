//! No-follow / Windows-junction-safe recursive tree deletion (`remove_tree_nofollow`).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use std::fs::{self, Metadata};
use std::io;
use std::path::Path;

use crate::error::{WtError, WtResult};

/// Recursively remove `path` WITHOUT EVER following symlinks or Windows NTFS
/// directory junctions at `path` or any descendant.
///
/// Read-only directories (`0o555`) are made owner-writable before unlinking
/// their children, and symlink/junction entries are unlinked directly so target
/// directories outside the tree remain completely untouched.
///
/// ```
/// use vibe_wt::ops_trash::remove_tree_nofollow;
///
/// let dir = tempfile::tempdir().unwrap();
/// let tree = dir.path().join("tree");
/// std::fs::create_dir_all(tree.join("sub")).unwrap();
/// std::fs::write(tree.join("sub/file.txt"), "data").unwrap();
/// remove_tree_nofollow(&tree).unwrap();
/// assert!(!tree.exists());
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn remove_tree_nofollow(path: &Path) -> WtResult<()> {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(WtError::io(path, err)),
    };

    if is_symlink_or_reparse(&meta) {
        return unlink_symlink_or_junction(path);
    }

    if !meta.is_dir() {
        return remove_file_clearing_readonly(path);
    }

    ensure_dir_writable(path, &meta)?;

    let entries = match fs::read_dir(path) {
        Ok(iter) => iter,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(WtError::io(path, err)),
    };

    for entry_res in entries {
        let entry = match entry_res {
            Ok(e) => e,
            Err(err) if err.kind() == io::ErrorKind::NotFound => continue,
            Err(err) => return Err(WtError::io(path, err)),
        };
        remove_tree_nofollow(&entry.path())?;
    }

    match fs::remove_dir(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(WtError::io(path, err)),
    }
}

pub(crate) fn is_symlink_or_reparse(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        meta.file_type().is_symlink()
            || (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0)
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}

fn unlink_symlink_or_junction(path: &Path) -> WtResult<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => {
            #[cfg(windows)]
            {
                let _ = err;
                match fs::remove_dir(path) {
                    Ok(()) => Ok(()),
                    Err(dir_err) if dir_err.kind() == io::ErrorKind::NotFound => Ok(()),
                    Err(dir_err) => Err(WtError::io(path, dir_err)),
                }
            }
            #[cfg(not(windows))]
            {
                Err(WtError::io(path, err))
            }
        }
    }
}

fn remove_file_clearing_readonly(path: &Path) -> WtResult<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::PermissionDenied => {
            if let Ok(meta) = fs::symlink_metadata(path) {
                make_owner_writable(path, &meta);
            }
            match fs::remove_file(path) {
                Ok(()) => Ok(()),
                Err(e2) if e2.kind() == io::ErrorKind::NotFound => Ok(()),
                Err(e2) => Err(WtError::io(path, e2)),
            }
        }
        Err(err) => Err(WtError::io(path, err)),
    }
}

fn make_owner_writable(path: &Path, meta: &Metadata) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = meta.permissions().mode();
        if mode & 0o200 == 0 {
            let mut perms = meta.permissions();
            perms.set_mode(mode | 0o200);
            let _ = fs::set_permissions(path, perms);
        }
    }
    #[cfg(not(unix))]
    {
        let mut perms = meta.permissions();
        if perms.readonly() {
            perms.set_readonly(false);
            let _ = fs::set_permissions(path, perms);
        }
    }
}

fn ensure_dir_writable(path: &Path, meta: &Metadata) -> WtResult<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = meta.permissions().mode();
        if mode & 0o700 != 0o700 {
            let mut perms = meta.permissions();
            perms.set_mode(mode | 0o700);
            fs::set_permissions(path, perms).map_err(|err| WtError::io(path, err))?;
        }
    }
    #[cfg(not(unix))]
    {
        let mut perms = meta.permissions();
        if perms.readonly() {
            perms.set_readonly(false);
            fs::set_permissions(path, perms).map_err(|err| WtError::io(path, err))?;
        }
    }
    Ok(())
}

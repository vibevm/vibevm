specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-CAS");

use crate::{Pinned, Project};
use cap_fs_ext::MetadataExt;
use cap_std::fs::File;
use std::io;
use vibe_core::manifest::change::{DELTA_LOCK, acquire_delta_lock};

/// Exclusive creation receipt, bound to the directory and file that supplied it.
/// ```
/// # fn main() -> anyhow::Result<()> {
/// let root = tempfile::tempdir()?;
/// let dir = vibe_safefs::Project::open(root.path())?.root_dir()?;
/// let guard: vibe_safefs::HeldDeltaLock<'_> = dir.create_delta_lock()?;
/// assert_eq!(dir.create_delta_lock().err().unwrap().kind(), std::io::ErrorKind::AlreadyExists);
/// drop(guard);
/// assert!(!root.path().join("delta.lock").exists());
/// # Ok(()) }
/// ```
#[must_use]
pub struct HeldDeltaLock<'a> {
    parent: &'a Pinned,
    file: File,
}

impl Pinned {
    /// Open the exclusive native delta writer slot, without adopting an existing entry.
    #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-CAS")]
    pub fn create_delta_lock(&self) -> io::Result<HeldDeltaLock<'_>> {
        acquire_delta_lock(|name, options| {
            let file = self.dir.open_with(name, options)?;
            Ok(HeldDeltaLock { parent: self, file })
        })
    }
}

impl Drop for HeldDeltaLock<'_> {
    fn drop(&mut self) {
        // An identity check at the held parent does not need read access to lock bytes.
        let named = self.parent.dir.symlink_metadata(DELTA_LOCK);
        if let (Ok(named), Ok(held)) = (named, self.file.metadata())
            && named.is_file()
            && (named.dev(), named.ino()) == (held.dev(), held.ino())
        {
            let _ = self.parent.dir.remove_file(DELTA_LOCK);
        }
    }
}

impl Project {
    /// Check that the selected absolute directory still resolves through its original ancestors.
    #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-CAS")]
    pub fn original_ancestry_matches(&self) -> bool {
        Self::open(self.root_path())
            .is_ok_and(|named| named.ancestor_identities == self.ancestor_identities)
    }
}

#[cfg(test)]
#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-CAS")]
fn foundation_delta_lock_guard() {
    let root = tempfile::tempdir().unwrap();
    let dir = Project::open(root.path()).unwrap().root_dir().unwrap();
    let guard = dir.create_delta_lock().unwrap();
    let path = root.path().join(DELTA_LOCK);
    assert_eq!(
        dir.create_delta_lock().err().unwrap().kind(),
        io::ErrorKind::AlreadyExists
    );
    std::fs::rename(&path, root.path().join("aside")).unwrap();
    std::fs::write(&path, b"").unwrap();
    drop(guard);
    assert_eq!(std::fs::read(&path).unwrap(), b"");
    #[cfg(unix)]
    {
        std::fs::remove_file(&path).unwrap();
        std::os::unix::fs::symlink("missing", &path).unwrap();
        assert_eq!(
            dir.create_delta_lock().err().unwrap().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert!(path.is_symlink());
    }
}

//! Transactions are serialized on a separate inode; readers see complete snapshots.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
use super::{FamilyDocument, invalid, lock};
use crate::{WtError, WtResult};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const MAX_BYTES: usize = 1_048_576;

fn check_size(size: usize) -> WtResult<()> {
    if size > MAX_BYTES {
        return Err(invalid("family.json exceeds the 1 MiB limit"));
    }
    Ok(())
}

fn read_snapshot(path: &Path) -> WtResult<Vec<u8>> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x0020_0000); // FILE_FLAG_OPEN_REPARSE_POINT
    }
    let io = |e| WtError::io(path, e);
    let file = options.open(path).map_err(io)?;
    let meta = file.metadata().map_err(io)?;
    if !meta.is_file() || vibe_reflink::is_symlink_or_junction(&meta) {
        return Err(invalid("family.json is not an ordinary file"));
    }
    #[cfg(windows)]
    if std::os::windows::fs::MetadataExt::file_attributes(&meta) & 0x400 != 0 {
        return Err(invalid("family.json is a reparse point"));
    }
    let mut bytes = Vec::new();
    file.take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(io)?;
    check_size(bytes.len())?;
    Ok(bytes)
}

/// Handle rooted at the Git common directory, shared by every linked checkout.
/// ```
/// use vibe_wt::family::FamilyStore;
/// let common = tempfile::tempdir().unwrap();
/// assert_eq!(FamilyStore::new(common.path()).read().unwrap().revision, 0);
/// ```
#[derive(Clone, Debug)]
pub struct FamilyStore {
    pub(super) common: PathBuf,
}
impl FamilyStore {
    /// Bind without reading or creating files.
    /// ```
    /// use vibe_wt::family::FamilyStore;
    /// let store = FamilyStore::new(std::path::Path::new("/repo/.git"));
    /// ```
    pub fn new(common: &Path) -> Self {
        Self {
            common: common.to_path_buf(),
        }
    }
    /// Read and validate one snapshot, without creating even the lock directory.
    /// ```
    /// use vibe_wt::family::FamilyStore;
    /// let dir = tempfile::tempdir().unwrap();
    /// assert!(FamilyStore::new(dir.path()).read().unwrap().nodes.is_empty());
    /// ```
    pub fn read(&self) -> WtResult<FamilyDocument> {
        Ok(self.load()?.0)
    }
    fn load(&self) -> WtResult<(FamilyDocument, Option<String>)> {
        let parent = self.common.join("vwt");
        let p = parent.join("family.json");
        if !lock::check(&parent, true)? || !lock::check(&p, false)? {
            return Ok((FamilyDocument::default(), None));
        }
        let bytes = read_snapshot(&p)?;
        let d: FamilyDocument = serde_json::from_slice(&bytes)
            .map_err(|e| invalid(format!("invalid family.json: {e}")))?;
        if d.revision == 0 {
            return Err(invalid("persisted zero revision"));
        }
        d.validate()?;
        Ok((d, Some(format!("{:x}", Sha256::digest(&bytes)))))
    }
    pub(super) fn change<T>(
        &self,
        mut edit: impl FnMut(&mut FamilyDocument) -> WtResult<T>,
    ) -> WtResult<(T, FamilyDocument)> {
        let deadline = Instant::now() + Duration::from_secs(2);
        let _guard = lock::acquire(&self.common, deadline)?;
        for _ in 0..3 {
            let (before, hash) = self.load()?;
            let mut after = before.clone();
            let result = edit(&mut after)?;
            if before != after {
                after.revision = before
                    .revision
                    .checked_add(1)
                    .ok_or_else(|| invalid("family revision exhausted"))?;
                after.prev_sha256.clone_from(&hash);
                after.validate()?;
            }
            let (current, current_hash) = self.load()?;
            if current_hash != hash || current.revision != before.revision {
                if current.revision < before.revision || current.next_id < before.next_id {
                    return Err(invalid("family version rolled back during transaction"));
                }
                if Instant::now() >= deadline {
                    break;
                }
                continue;
            }
            if before != after {
                let parent = self.common.join("vwt");
                let p = parent.join("family.json");
                let bytes =
                    serde_json::to_vec_pretty(&after).map_err(|e| invalid(e.to_string()))?;
                persist_snapshot(&parent, &p, &bytes)?;
            }
            return Ok((result, after));
        }
        Err(invalid("family compare-and-swap conflict; retry"))
    }
}

fn persist_snapshot(parent: &Path, p: &Path, bytes: &[u8]) -> WtResult<()> {
    check_size(bytes.len())?;
    let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(|e| WtError::io(parent, e))?;
    temp.write_all(bytes)
        .and_then(|()| temp.as_file().sync_all())
        .map_err(|e| WtError::io(p, e))?;
    temp.persist(p).map_err(|e| WtError::io(p, e.error))?;
    lock::sync_dir(parent)
}

#[test]
fn vfs1_family_store_read_rejects_oversized_symlink_special_and_write_overflow_without_lock() {
    let dir = tempfile::tempdir().unwrap();
    let store = FamilyStore::new(dir.path());
    let parent = dir.path().join("vwt");
    assert!(store.read().unwrap().nodes.is_empty());
    assert!(!parent.exists());
    fs::create_dir(&parent).unwrap();
    let p = parent.join("family.json");
    let doc = FamilyDocument {
        revision: 1,
        ..Default::default()
    };
    let mut bytes = serde_json::to_vec(&doc).unwrap();
    bytes.resize(MAX_BYTES, b' ');
    persist_snapshot(&parent, &p, &bytes).unwrap();
    assert_eq!(store.read().unwrap(), doc);
    bytes.push(b' ');
    assert!(persist_snapshot(&parent, &p, &bytes).is_err());
    assert_eq!(store.read().unwrap(), doc);
    fs::write(&p, bytes).unwrap();
    assert!(store.read().unwrap_err().to_string().contains("1 MiB"));
    fs::remove_file(&p).unwrap();
    #[cfg(unix)]
    {
        let target = dir.path().join("valid.json");
        fs::write(&target, serde_json::to_vec(&doc).unwrap()).unwrap();
        std::os::unix::fs::symlink(&target, &p).unwrap();
        assert!(store.read().is_err());
        assert!(read_snapshot(&p).is_err());
        fs::remove_file(&p).unwrap();
        assert!(
            std::process::Command::new("mkfifo")
                .arg(&p)
                .status()
                .unwrap()
                .success()
        );
        assert!(store.read().is_err());
        assert!(read_snapshot(&p).is_err());
        fs::remove_file(&p).unwrap();
    }
    fs::create_dir(&p).unwrap();
    assert!(store.read().is_err());
    assert!(!parent.join("family.lock").exists());
}

//! Transactions are serialized on a separate inode; readers see complete snapshots.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
use super::{FamilyDocument, invalid, lock};
use crate::{WtError, WtResult};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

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
        let bytes = fs::read(&p).map_err(|e| WtError::io(&p, e))?;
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
                let mut temp = tempfile::NamedTempFile::new_in(&parent)
                    .map_err(|e| WtError::io(&parent, e))?;
                temp.write_all(&bytes)
                    .and_then(|()| temp.as_file().sync_all())
                    .map_err(|e| WtError::io(&p, e))?;
                temp.persist(&p).map_err(|e| WtError::io(&p, e.error))?;
                lock::sync_dir(&parent)?;
            }
            return Ok((result, after));
        }
        Err(invalid("family compare-and-swap conflict; retry"))
    }
}

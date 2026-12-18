//! Transactions are serialized on a separate inode; readers see complete snapshots.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
use super::{FamilyDocument, backend, invalid, lock, migration};
use crate::WtResult;
use sha2::{Digest, Sha256};
use std::{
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
        let mut doc = if let Some(db) = self.existing()? {
            backend::snapshot(&db)?.1
        } else {
            self.legacy()?.map(|(doc, _)| doc).unwrap_or_default()
        };
        migration::upgrade_v1_to_v2(&mut doc, Some(&self.common))?;
        Ok(doc)
    }
    pub(crate) fn change<T>(
        &self,
        edit: impl FnOnce(&mut FamilyDocument) -> WtResult<T>,
    ) -> WtResult<(T, FamilyDocument)> {
        let _guard = lock::acquire(&self.common, Instant::now() + Duration::from_secs(2))?;
        if self.existing()?.is_none()
            && let Some((doc, bytes)) = self.legacy()?
            && doc.schema == 1
        {
            migration::write_v1_backup_once(&self.common, &bytes)?;
        }
        let mut db = self.writer()?;
        self.migrate(&mut db)?;
        let (engine, before) = if backend::marked(&db)? {
            backend::snapshot(&db)?
        } else {
            (0, FamilyDocument::default())
        };
        let mut after = before.clone();
        let upgraded = migration::upgrade_v1_to_v2(&mut after, Some(&self.common))?;
        let result = edit(&mut after)?;
        if before == after {
            return Ok((result, after));
        }
        after.validate()?;
        if upgraded {
            if db.revision().map_err(backend::db_error)? != engine {
                return Err(invalid("family.db: revision conflict before backup"));
            }
            let raw = if let Some((doc, bytes)) = self.legacy()?
                && doc.schema == 1
            {
                bytes
            } else {
                let mut value =
                    serde_json::to_value(&before).map_err(|e| invalid(e.to_string()))?;
                let object = value
                    .as_object_mut()
                    .ok_or_else(|| invalid("invalid family document"))?;
                object.remove("places");
                object.remove("branches");
                serde_json::to_vec_pretty(&value).map_err(|e| invalid(e.to_string()))?
            };
            migration::write_v1_backup_once(&self.common, &raw)?;
        }
        after.revision = before
            .revision
            .checked_add(1)
            .ok_or_else(|| invalid("family revision exhausted"))?;
        after.prev_sha256 = if engine == 0 {
            None
        } else {
            let canonical = serde_json::to_vec(&before).map_err(|e| invalid(e.to_string()))?;
            Some(format!("{:x}", Sha256::digest(canonical)))
        };
        let bytes = serde_json::to_vec(&after).map_err(|e| invalid(e.to_string()))?;
        migration::check_size(bytes.len())?;
        let revision = if engine == 0 {
            backend::initialize(&mut db, &bytes)?
        } else {
            db.write_json(&bytes, &backend::family_specs(), Some(engine))
                .map_err(backend::db_error)?
                .revision
        };
        let _ = db.project(revision, "family.json", false);
        Ok((result, after))
    }
}

#[test]
fn vfs1_family_store_read_rejects_oversized_symlink_special_and_write_overflow_without_lock() {
    use super::migration::{MAX_BYTES, MAX_V2_BYTES, check_size, read_snapshot};
    use std::fs;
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
    fs::write(&p, &bytes).unwrap();
    assert_eq!(store.read().unwrap(), doc);
    bytes.push(b' ');
    assert!(check_size(MAX_V2_BYTES).is_ok());
    assert!(check_size(MAX_V2_BYTES + 1).is_err());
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
        assert!(read_snapshot(&p, MAX_BYTES).is_err());
        fs::remove_file(&p).unwrap();
        assert!(
            std::process::Command::new("mkfifo")
                .arg(&p)
                .status()
                .unwrap()
                .success()
        );
        assert!(store.read().is_err());
        assert!(read_snapshot(&p, MAX_BYTES).is_err());
        fs::remove_file(&p).unwrap();
    }
    fs::create_dir(&p).unwrap();
    assert!(store.read().is_err());
    assert!(!parent.join("family.lock").exists());
}

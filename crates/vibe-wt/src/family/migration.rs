//! Strict legacy import. Never write back to the original snapshot.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-INTEGRATION");
use super::{FamilyDocument, FamilyStore, invalid, lock};
use crate::{WtError, WtResult};
use std::{fs, io::Read, path::Path};
pub(super) const MAX_BYTES: usize = 1_048_576;

pub(super) fn check_size(size: usize) -> WtResult<()> {
    if size > MAX_BYTES {
        return Err(invalid("family.json exceeds the 1 MiB limit"));
    }
    Ok(())
}

pub(super) fn read_snapshot(path: &Path, limit: usize) -> WtResult<Vec<u8>> {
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
    file.take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(io)?;
    if bytes.len() > limit {
        return Err(invalid(if limit == MAX_BYTES {
            "family.json exceeds the 1 MiB limit"
        } else {
            "family shadow exceeds size limit"
        }));
    }
    Ok(bytes)
}

pub(super) fn validate_persisted(doc: &FamilyDocument) -> WtResult<()> {
    if doc.revision == 0 {
        return Err(invalid("persisted zero revision"));
    }
    doc.validate()
}
impl FamilyStore {
    pub(super) fn legacy(&self) -> WtResult<Option<(FamilyDocument, Vec<u8>)>> {
        let parent = self.common.join("vwt");
        let path = parent.join("family.json");
        if !lock::check(&parent, true)? || !lock::check(&path, false)? {
            return Ok(None);
        }
        let bytes = read_snapshot(&path, MAX_BYTES)?;
        let doc = serde_json::from_slice(&bytes)
            .map_err(|e| invalid(format!("invalid family.json: {e}")))?;
        validate_persisted(&doc)?;
        Ok(Some((doc, bytes)))
    }
    pub(super) fn migrate(&self, db: &mut jsonslug::Store) -> WtResult<()> {
        if !super::backend::marked(db)?
            && let Some((_, bytes)) = self.legacy()?
        {
            let revision = super::backend::initialize(db, &bytes)?;
            let _ = db.project(revision, "family.json", false);
        }
        Ok(())
    }
}

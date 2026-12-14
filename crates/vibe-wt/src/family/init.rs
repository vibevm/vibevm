//! Bootstrap the family once, including an empty inventory in a bare repository.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-INTEGRATION");
use super::{FamilyDocument, FamilyStore, backend, invalid, inventory, lock, migration, reconcile};
use crate::{WtError, WtResult};
use std::{
    io::ErrorKind,
    path::Path,
    time::{Duration, Instant},
};

/// First-command outcome; revision is the domain revision, not the projection revision.
/// ```no_run
/// use vibe_wt::family::{InitReport, ensure_initialized};
/// let common = std::path::Path::new("/repo/.git");
/// let init: InitReport = ensure_initialized(common)?;
/// assert_eq!(ensure_initialized(common)?.revision, init.revision);
/// # Ok::<(), vibe_wt::WtError>(())
/// ```
#[derive(Debug)]
pub struct InitReport {
    pub initialized: bool,
    pub migrated: bool,
    pub revision: u64,
}

/// Initialize from a validated legacy document or the complete live Git inventory.
pub fn ensure_initialized(common_dir: &Path) -> WtResult<InitReport> {
    let store = FamilyStore::new(common_dir);
    let existing = || {
        Ok(InitReport {
            initialized: false,
            migrated: false,
            revision: store.read()?.revision,
        })
    };
    if store.is_initialized()? {
        if backend::snapshot(
            &store
                .existing()?
                .ok_or_else(|| invalid("family disappeared"))?,
        )?
        .1
        .schema
            == 1
        {
            let (_, doc) = store.change(|_| Ok(()))?;
            return Ok(InitReport {
                initialized: false,
                migrated: true,
                revision: doc.revision,
            });
        }
        return existing();
    }
    let _guard = lock::acquire(common_dir, Instant::now() + Duration::from_secs(2))?;
    if store.is_initialized()? {
        return existing();
    }
    let (revision, bytes, migrated) = if let Some((mut doc, bytes)) = store.legacy()? {
        if migration::upgrade_v1_to_v2(&mut doc, Some(common_dir))? {
            migration::write_v1_backup_once(common_dir, &bytes)?;
        }
        (
            doc.revision,
            serde_json::to_vec(&doc).map_err(|e| invalid(e.to_string()))?,
            true,
        )
    } else {
        let mut doc = FamilyDocument {
            revision: 1,
            ..Default::default()
        };
        reconcile::overlay(&mut doc, inventory::read(common_dir)?, common_dir)?;
        doc.validate()?;
        let bytes = serde_json::to_vec(&doc).map_err(|e| invalid(e.to_string()))?;
        migration::check_size(bytes.len())?;
        (doc.revision, bytes, false)
    };
    let mut db = store.writer()?;
    let engine = backend::initialize(&mut db, &bytes)?;
    let _ = db.project(engine, "family.json", false);
    Ok(InitReport {
        initialized: true,
        migrated,
        revision,
    })
}

/// Only an OS permission failure qualifies, never an invalid document or unsafe path.
pub fn is_readonly_fs_error(error: &WtError) -> bool {
    matches!(error, WtError::Io { source, .. } if matches!(source.kind(), ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem))
}

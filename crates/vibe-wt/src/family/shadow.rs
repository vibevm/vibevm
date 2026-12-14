//! A projection is a derived view. Its publication never determines commit success.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-INTEGRATION");
use super::{FamilyDocument, FamilyStore, ProjectionStatus, backend, invalid, lock, migration};
use crate::WtResult;
use serde::Deserialize;
use std::path::PathBuf;

/// Publication outcome and the revision actually recorded by SQLite.
/// ```no_run
/// use vibe_wt::family::{FamilyStore, ShadowFlushReport};
/// let store = FamilyStore::new(std::path::Path::new("/repo/.git"));
/// let report: ShadowFlushReport = store.flush_shadow()?;
/// println!("last published: {:?}", report.projection_revision);
/// # Ok::<(), vibe_wt::WtError>(())
/// ```
#[derive(Debug)]
pub struct ShadowFlushReport {
    pub engine_revision: u64,
    pub projection_status: ProjectionStatus,
    pub projection_revision: Option<u64>,
    pub journal_mode: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    engine: String,
    source: String,
    read_only: bool,
    revision: u64,
}

// Parse from bytes directly: deserializing via Value would collapse duplicate keys
// before the envelope, domain structs, and family map visitors could reject them.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Shadow {
    #[serde(rename = "_projection")]
    envelope: Envelope,
    #[serde(flatten)]
    doc: FamilyDocument,
}

impl FamilyStore {
    /// Location of the read-only, human-readable sibling projection.
    pub fn shadow_path(&self) -> PathBuf {
        self.db_path().with_file_name("family.json")
    }

    /// Validate the complete projection envelope and family graph without consulting SQLite.
    pub fn read_shadow(&self) -> WtResult<FamilyDocument> {
        let parent = self.common.join("vwt");
        if !lock::check(&parent, true)? || !lock::check(&parent.join("family-store"), true)? {
            return Err(invalid("missing family shadow directory"));
        }
        // Pretty printing can expand the bounded compact family document.
        let bytes = migration::read_snapshot(&self.shadow_path(), 16 * migration::MAX_BYTES)?;
        let mut shadow: Shadow = serde_json::from_slice(&bytes)
            .map_err(|e| invalid(format!("invalid family shadow: {e}")))?;
        let Envelope {
            engine,
            source,
            read_only,
            revision: _revision,
        } = shadow.envelope;
        if engine != "jsonslug" || source != "family.db" || !read_only {
            return Err(invalid("invalid family projection envelope"));
        }
        migration::validate_persisted(&shadow.doc)?;
        migration::upgrade_v1_to_v2(&mut shadow.doc, Some(&self.common))?;
        Ok(shadow.doc)
    }

    /// Attempt non-forced publication. Conflict leaves externally edited bytes untouched.
    pub fn flush_shadow(&self) -> WtResult<ShadowFlushReport> {
        if !self.is_initialized()? {
            return Err(invalid("family store not initialized"));
        }
        let mut db = self.writer()?;
        if !backend::marked(&db)? {
            return Err(invalid("family store not initialized"));
        }
        let engine_revision = db.revision().map_err(backend::db_error)?;
        let (_, projection_status) = db.project(engine_revision, "family.json", false);
        Ok(ShadowFlushReport {
            engine_revision,
            projection_status,
            projection_revision: db.projection_revision().map_err(backend::db_error)?,
            journal_mode: db.effective_journal_mode().into(),
        })
    }
}

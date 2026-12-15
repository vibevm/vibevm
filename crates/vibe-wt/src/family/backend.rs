//! Direct database access. A revision alone is not evidence that this is a family store.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-INTEGRATION");
use super::{FamilyDocument, FamilyNode, FamilyStore, invalid};
use crate::{WtError, WtResult};
use jsonslug::{CollectionSpec, Durability, InitOutcome, JsonslugError, Store};
use std::path::PathBuf;

pub(crate) const FAMILY_INIT_MARKER: &str = "vwt_family_v1";

pub(super) fn family_specs() -> [CollectionSpec; 4] {
    fn spec(name: &str, index: &[&str], fts: &[&str]) -> CollectionSpec {
        CollectionSpec {
            name: name.into(),
            index_paths: index.iter().map(|s| (*s).into()).collect(),
            fts_paths: fts.iter().map(|s| (*s).into()).collect(),
        }
    }
    [
        spec(
            "places",
            &["git_id", "parent_place", "label", "path"],
            &["label", "path", "id"],
        ),
        spec(
            "branches",
            &["full_ref", "name", "logical_parent", "merge_target"],
            &["name", "full_ref"],
        ),
        spec(
            "nodes",
            &["git_id", "parent_id", "branch", "path"],
            &["branch", "path", "id"],
        ),
        spec(
            "pending",
            &[
                "node_id",
                "parent_id",
                "kind",
                "phase",
                "expected_path",
                "expected_branch",
            ],
            &[],
        ),
    ]
}

pub(super) fn marked(db: &Store) -> WtResult<bool> {
    // The marker is monotonic. Observe the revision first so a racing genesis
    // cannot look like a non-pristine database without a marker.
    let rev = db.revision().map_err(db_error)?;
    if db.has_init_marker(FAMILY_INIT_MARKER).map_err(db_error)? {
        return Ok(true);
    }
    if rev != 0 {
        return Err(invalid(
            "refusing non-pristine database without family marker",
        ));
    }
    Ok(false)
}

pub(super) fn db_error(err: JsonslugError) -> WtError {
    invalid(format!("family.db: {err}"))
}

pub(super) fn snapshot(db: &Store) -> WtResult<(u64, FamilyDocument)> {
    let (rev, value) = db.snapshot().map_err(db_error)?;
    let doc = serde_json::from_value(value).map_err(|e| invalid(e.to_string()))?;
    super::migration::validate_persisted(&doc)?;
    Ok((rev, doc))
}

pub(super) fn initialize(db: &mut Store, bytes: &[u8]) -> WtResult<u64> {
    match db
        .initialize_once(bytes, &family_specs(), FAMILY_INIT_MARKER)
        .map_err(db_error)?
    {
        InitOutcome::Initialized { revision } => Ok(revision),
        InitOutcome::AlreadyInitialized { .. } => Err(invalid("family initialization conflict")),
    }
}

impl FamilyStore {
    /// Search physical labels without creating storage.
    /// ```
    /// let d = tempfile::tempdir().unwrap();
    /// assert!(vibe_wt::family::FamilyStore::new(d.path()).search_places("topic", 10).unwrap().is_empty());
    /// ```
    pub fn search_places(&self, query: &str, limit: usize) -> WtResult<Vec<super::PlaceRecord>> {
        let Some(db) = self.existing()? else {
            return Ok(vec![]);
        };
        db.search("places", query, limit)
            .map_err(db_error)?
            .into_iter()
            .map(|v| serde_json::from_value(v).map_err(|e| invalid(e.to_string())))
            .collect()
    }
    /// Search canonical branch records without creating storage.
    /// ```
    /// let d = tempfile::tempdir().unwrap();
    /// assert!(vibe_wt::family::FamilyStore::new(d.path()).search_branches("topic", 10).unwrap().is_empty());
    /// ```
    pub fn search_branches(&self, query: &str, limit: usize) -> WtResult<Vec<super::BranchRecord>> {
        let Some(db) = self.existing()? else {
            return Ok(vec![]);
        };
        db.search("branches", query, limit)
            .map_err(db_error)?
            .into_iter()
            .map(|v| serde_json::from_value(v).map_err(|e| invalid(e.to_string())))
            .collect()
    }
    /// Location of the authoritative SQLite document.
    pub fn db_path(&self) -> PathBuf {
        self.common.join("vwt/family-store/family.db")
    }

    pub(super) fn writer(&self) -> WtResult<Store> {
        Store::open_with_durability(&self.db_path(), Durability::Full).map_err(db_error)
    }
    pub(super) fn existing(&self) -> WtResult<Option<Store>> {
        match Store::open_existing(&self.db_path()).map_err(db_error)? {
            Some(db) if marked(&db)? => Ok(Some(db)),
            _ => Ok(None),
        }
    }
    /// Check the family marker without creating storage or importing legacy data.
    pub fn is_initialized(&self) -> WtResult<bool> {
        Ok(self.existing()?.is_some())
    }

    /// Search indexed branch names, paths and family IDs without opening a writer.
    pub fn search_nodes(&self, query: &str, limit: usize) -> WtResult<Vec<FamilyNode>> {
        let Some(db) = self.existing()? else {
            return Ok(Vec::new());
        };
        db.search("nodes", query, limit)
            .map_err(db_error)?
            .into_iter()
            .map(|v| serde_json::from_value(v).map_err(|e| invalid(e.to_string())))
            .collect()
    }
    /// Release a daemon handle if a leader already exists. Ordinary removal does not need this.
    pub fn evict_if_running(&self, opts: &jsonslug::daemon::Options) -> WtResult<bool> {
        jsonslug::daemon::evict_if_running(opts, &self.db_path()).map_err(db_error)
    }
}

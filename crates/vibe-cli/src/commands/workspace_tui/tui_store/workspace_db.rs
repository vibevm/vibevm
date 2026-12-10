//! The shared workspace cache is authoritative; neither projections nor hot-cache snapshots are write inputs.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-INTEGRATION");
use super::{dir_meta_cache::DirMeta, filesystem};
use anyhow::{Context, Result, ensure};
use jsonslug::{CollectionSpec, Durability, JsonslugError, Store};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
};

const WORKSPACE_INIT_MARKER: &str = "vibe_workspace_v2";
pub(super) const SHADOW: &str = "dir_meta_cache.json";
pub fn workspace_db_path(root: &Path) -> PathBuf {
    root.join("workspace-db").join("workspace.db")
}
#[allow(dead_code)] // Exposed alongside the DB path for readers of the advisory shadow.
pub fn workspace_shadow_path(root: &Path) -> PathBuf {
    root.join("workspace-db").join(SHADOW)
}

#[derive(Clone, Copy)]
pub(super) struct WorkspaceLimits {
    pub max_entries: usize,
    pub max_bytes: usize,
}
impl Default for WorkspaceLimits {
    fn default() -> Self {
        Self {
            max_entries: 10_000,
            max_bytes: 32 * 1024 * 1024,
        }
    }
}
fn entries_spec() -> CollectionSpec {
    CollectionSpec {
        name: "entries".into(),
        index_paths: [
            "git_common_dir",
            "family_id",
            "vibe_coord",
            "probed_at_unix_ms",
        ]
        .map(String::from)
        .into(),
        fts_paths: [
            "basename",
            "path",
            "project_name",
            "worktree_branch",
            "family_id",
        ]
        .map(String::from)
        .into(),
    }
}
#[derive(Serialize, Deserialize)]
struct StoredDirMeta {
    #[serde(flatten)]
    meta: DirMeta,
    basename: String,
    project_name: Option<String>,
    last_seen_order: u64,
}
#[derive(Serialize, Deserialize)]
struct Document {
    schema: u8,
    next_order: u64,
    entries: BTreeMap<String, StoredDirMeta>,
}
impl Document {
    fn empty() -> Self {
        Self {
            schema: 2,
            next_order: 0,
            entries: BTreeMap::new(),
        }
    }
    fn decode(value: Value) -> Result<Self> {
        let doc: Self = serde_json::from_value(value)?;
        ensure!(doc.schema == 2, "unsupported workspace cache schema");
        Ok(doc)
    }
    fn insert(&mut self, meta: DirMeta) -> Result<()> {
        let path = vibe_wt::strip_verbatim_prefix(&meta.path);
        let key = path.to_string_lossy().into_owned();
        let basename = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let project_name = meta
            .vibe_coord
            .as_deref()
            .and_then(|c| c.split_once('/'))
            .map(|(_, n)| n.to_owned());
        self.next_order = self
            .next_order
            .checked_add(1)
            .context("workspace order overflow")?;
        self.entries.insert(
            key,
            StoredDirMeta {
                meta,
                basename,
                project_name,
                last_seen_order: self.next_order,
            },
        );
        Ok(())
    }
    fn bounded_bytes(mut self, limits: WorkspaceLimits) -> Result<Vec<u8>> {
        let bytes = serde_json::to_vec(&self)?;
        if self.entries.len() <= limits.max_entries && bytes.len() <= limits.max_bytes {
            return Ok(bytes);
        }
        let mut size = bytes.len();
        drop(bytes);
        let mut oldest: Vec<_> = self
            .entries
            .iter()
            .map(|(k, r)| (r.last_seen_order, k.clone()))
            .collect();
        oldest.sort_unstable();
        for (_, key) in oldest {
            if self.entries.len() <= limits.max_entries && size <= limits.max_bytes {
                break;
            }
            if let Some(row) = self.entries.remove(&key) {
                // Compact JSON map: escaped key, colon, row, and one comma unless it was the last row.
                size -= serde_json::to_vec(&key)?.len()
                    + 1
                    + serde_json::to_vec(&row)?.len()
                    + usize::from(!self.entries.is_empty());
            }
        }
        ensure!(
            size <= limits.max_bytes,
            "workspace byte budget below empty document size"
        );
        Ok(serde_json::to_vec(&self)?)
    }
}
fn legacy(root: &Path) -> Result<Document> {
    #[derive(Deserialize)]
    struct Legacy {
        schema: u8,
        entries: Vec<Value>,
    }
    let mut doc = Document::empty();
    let bytes = match filesystem::read(&root.join(SHADOW)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(doc),
        other => other?,
    };
    let old: Legacy = serde_json::from_slice(&bytes)?;
    ensure!(old.schema == 1, "unsupported legacy cache schema");
    for value in old.entries {
        if let Ok(meta) = serde_json::from_value(value) {
            doc.insert(meta)?;
        }
    }
    Ok(doc)
}
pub(super) fn open_workspace(root: &Path, limits: WorkspaceLimits) -> Result<Store> {
    let mut store = Store::open_with_durability(&workspace_db_path(root), Durability::Normal)?;
    if !store.has_init_marker(WORKSPACE_INIT_MARKER)? {
        let doc = legacy(root).unwrap_or_else(|error| {
            tracing::warn!(%error, "legacy workspace cache unreadable; leaving it untouched");
            Document::empty()
        });
        store.initialize_once(
            &doc.bounded_bytes(limits)?,
            &[entries_spec()],
            WORKSPACE_INIT_MARKER,
        )?;
    }
    Ok(store)
}
pub(super) fn upsert_batch(
    store: &mut Store,
    deltas: &[DirMeta],
    limits: WorkspaceLimits,
) -> Result<u64> {
    for attempt in 0..=5 {
        let (rev, value) = store.snapshot()?;
        let mut doc = Document::decode(value)?;
        for row in deltas {
            doc.insert(row.clone())?;
        }
        match store.write_json(&doc.bounded_bytes(limits)?, &[entries_spec()], Some(rev)) {
            Err(JsonslugError::Conflict { .. }) if attempt < 5 => continue,
            result => return Ok(result?.revision),
        }
    }
    anyhow::bail!("workspace write retries exhausted")
}
pub fn read_if_newer(store: &Store, last_rev: u64) -> Option<(u64, Vec<DirMeta>)> {
    if store.revision().ok()? <= last_rev {
        return None;
    }
    let (rev, value) = store.snapshot().ok()?;
    let mut rows: Vec<_> = Document::decode(value)
        .ok()?
        .entries
        .into_values()
        .collect();
    rows.sort_by_key(|r| r.last_seen_order);
    Some((rev, rows.into_iter().map(|r| r.meta).collect()))
}
#[allow(dead_code)] // F1 search consumes this read-only adapter in D2-05.
pub fn search_entries(db_path: &Path, query: &str, limit: usize) -> Vec<DirMeta> {
    let read = || -> Result<Vec<DirMeta>> {
        let Some(store) = Store::open_existing(db_path)? else {
            return Ok(Vec::new());
        };
        if !store.has_init_marker(WORKSPACE_INIT_MARKER)? {
            return Ok(Vec::new());
        }
        Ok(store
            .search("entries", query, limit)?
            .into_iter()
            .map(serde_json::from_value)
            .collect::<serde_json::Result<_>>()?)
    };
    read().unwrap_or_default()
}

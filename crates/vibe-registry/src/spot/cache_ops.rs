//! Offline cache inventory, capability-contained cleanup and sanitized mirror storage.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#TG-CACHE");
use serde::{Deserialize, Serialize};
use std::path::Path;

mod inventory;
mod local_store;
mod prune;
mod storage;
#[cfg(test)]
mod tests;
pub use inventory::inspect_local_cache;
pub use prune::{prune_cache_entries, prune_cache_entries_checked};
pub use storage::{
    load_mirror_snapshot, read_cached_archive, read_cached_cover, store_cached_archive,
    store_cached_cover, store_mirror_snapshot,
};
pub type CacheError = anyhow::Error;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct MirrorEntry {
    pub group: String,
    pub name: String,
    pub version: String,
    pub content_sha256: String,
    pub description: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct MirrorSnapshot {
    pub repo_id: String,
    pub generation: u64,
    pub account_id: String,
    pub repo_alias: Option<String>,
    pub entries: Vec<MirrorEntry>,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CacheInventory {
    pub fingerprint: String,
    pub repositories: Vec<CachedRepository>,
    pub total_bytes: u64,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CachedRepository {
    /// Opaque selection identity, not a filesystem path.
    pub cache_id: String,
    pub repo_alias: String,
    pub account_alias: Option<String>,
    pub account_id: String,
    pub repo_id: String,
    pub meta_generation: Option<u64>,
    pub meta_entries_count: usize,
    pub cached_packages: Vec<CachedPackage>,
    pub meta_bytes: u64,
    pub blob_bytes: u64,
    pub thumbnail_bytes: u64,
    pub peer_cache_bytes: u64,
    pub total_bytes: u64,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedPackage {
    pub group: String,
    pub name: String,
    pub version: String,
    pub content_sha256: String,
    pub local_archive_present: bool,
    /// Removable archive bytes inside tg/cache; excludes external content store.
    pub archive_bytes: u64,
    pub recoverable_from_store: bool,
    pub cached_cover_present: bool,
    pub cover_bytes: u64,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CachePruneSelection {
    pub repos: Vec<String>,
    pub packages: Vec<PackageSelection>,
    pub thumbnails_only: bool,
    pub peers_only: bool,
    pub all: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageSelection {
    pub repo_id: String,
    pub group: String,
    pub name: String,
    pub version: String,
    /// Exact digest observed in the inventory; stale selections fail closed.
    pub content_sha256: String,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CachePruneReport {
    pub removed_files: usize,
    pub freed_bytes: u64,
}

const MAX_FILES: usize = 20_000;
const MAX_META: usize = 16 * 1024 * 1024;
const MAX_ARCHIVE: usize = 256 * 1024 * 1024;
fn project(settings: &Path) -> Result<vibe_safefs::Project, CacheError> {
    vibe_safefs::Project::open(settings)
}
fn digest_valid(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn component(value: &str) -> Result<(), CacheError> {
    vibe_safefs::ensure_safe_component(value)?;
    anyhow::ensure!(!value.contains(['/', '\\']), "invalid cache identity");
    Ok(())
}

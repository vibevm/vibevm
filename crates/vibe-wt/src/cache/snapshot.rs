specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use super::{Cache, bounded, identity};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

/// One display-only observation. Missing optional fields mean unknown, never clean/passed.
/// ```
/// let s=vibe_wt::cache::Snapshot::default();
/// assert!(s.dirty.is_none());
/// ```
#[derive(Default, Serialize, Deserialize, Clone)]
pub struct Snapshot {
    pub branch: Option<String>,
    pub dirty: Option<bool>,
    pub ahead: Option<usize>,
    pub behind: Option<usize>,
    pub slot: Option<u32>,
    pub hook: Option<String>,
    pub ci: Option<String>,
}
impl Snapshot {
    /// Publish in the fixed table. Both paths must already be canonical.
    /// ```
    /// let d=tempfile::tempdir()?;
    /// assert!(vibe_wt::cache::Snapshot::default().save(d.path(),d.path(),1));
    /// # Ok::<(),std::io::Error>(())
    /// ```
    pub fn save(&self, common: &Path, tree: &Path, at: u64) -> bool {
        Cache::new(common).save_snapshot(&identity(common, tree), at, self)
    }
    /// Read exactly one bounded slot, comparing the entire worktree digest. Return sample age.
    /// ```
    /// let d=tempfile::tempdir()?;
    /// assert!(vibe_wt::cache::Snapshot::load(d.path(),d.path(),1).is_none());
    /// # Ok::<(),std::io::Error>(())
    /// ```
    pub fn load(common: &Path, tree: &Path, at: u64) -> Option<(Self, u64)> {
        let r = Cache::new(common).snapshot(&identity(common, tree))?;
        Some((r.value, at.checked_sub(r.observed)?))
    }
}
/// Version 1 of `vwt/hooks/index.json`: `{"version":1,"worktrees":{"<canonical path>":{"state":"running"}}}`.
/// Accepts the runner ledger (`schema:1`) and legacy badges (`version:1`). Unknown states have no badge.
/// ```
/// let d=tempfile::tempdir()?;
/// assert!(vibe_wt::cache::HookIndex::load(d.path()).badge(d.path()).is_none());
/// # Ok::<(),std::io::Error>(())
/// ```
#[derive(Default, Deserialize)]
pub struct HookIndex {
    #[serde(alias = "schema")]
    version: u8,
    worktrees: BTreeMap<PathBuf, Badge>,
}
#[derive(Deserialize)]
struct Badge {
    state: String,
}
impl HookIndex {
    /// Read once per inventory, never during prompt rendering.
    /// ```
    /// let _ = vibe_wt::cache::HookIndex::load(std::path::Path::new(".git"));
    /// ```
    pub fn load(common: &Path) -> Self {
        bounded(&common.join("vwt/hooks/index.json"), 1024 * 1024)
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }
    /// Lookup a known badge for a canonical worktree path.
    /// ```
    /// assert_eq!(vibe_wt::cache::HookIndex::default().badge(std::path::Path::new(".")),None);
    /// ```
    pub fn badge(&self, tree: &Path) -> Option<&str> {
        let s = self.worktrees.get(tree)?.state.as_str();
        (self.version == 1
            && matches!(
                s,
                "pending"
                    | "running"
                    | "passed"
                    | "failed"
                    | "skipped"
                    | "queued"
                    | "starting"
                    | "cancelling"
                    | "succeeded"
                    | "cancelled"
                    | "orphaned"
            ))
        .then_some(s)
    }
}

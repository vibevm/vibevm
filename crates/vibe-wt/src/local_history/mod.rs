#![deny(unsafe_code)]
//! Local, byte-exact snapshots. No repository objects or refs are modified.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
);
mod blobs;
mod diff;
mod gc;
pub mod hooks;
pub use hooks::{
    CapturedRevert, RevertExcludeReason, RevertHistoryPreflight, capture_before_reversible_revert,
    preflight_reversible_revert,
};
#[cfg(test)]
mod hooks_tests;
mod schema;
mod store;
pub use store::HistoryReader;
#[cfg(test)]
mod tests;
mod tree;
pub use crate::config::HistoryPrefs;
use crate::{
    WtEnv, WtError, WtResult,
    secret_filter::{is_binary_head, is_secret_path},
};
pub use diff::unified_diff;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

fn invalid(reason: impl ToString) -> WtError {
    WtError::InvalidInput {
        field: "local-history".into(),
        reason: reason.to_string(),
    }
}
trait DbResult<T> {
    fn wt(self) -> WtResult<T>;
}
impl<T> DbResult<T> for rusqlite::Result<T> {
    fn wt(self) -> WtResult<T> {
        self.map_err(invalid)
    }
}
fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HistoryReason {
    Open,
    Save,
    BeforeOpen,
    BeforeSave,
    ExternalChange,
    BeforeDelete,
    BeforeRestore,
    BeforeRollback,
    Rename,
    Label,
    Pull,
    Advance,
    SwitchInPlace,
    Shell,
    Hook,
    BeforeMerge,
    BeforeRebase,
    BeforeAdvance,
    BeforeConflictResolve,
    BeforeShelve,
    BeforeUndo,
    ExternalCommand,
    Transferred,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorktreeScope {
    One(String),
    All,
}
#[derive(Debug, Clone, Serialize)]
pub struct HistoryEntry {
    pub id: i64,
    pub updated_at_ms: u64,
    pub created_at_ms: u64,
    pub worktree_key: String,
    pub rel_path: PathBuf,
    pub old_rel_path: Option<PathBuf>,
    pub op_id: Option<String>,
    pub reason: HistoryReason,
    pub label: Option<String>,
    pub sha256: Option<String>,
    pub byte_len: u64,
    pub is_deleted: bool,
    pub is_binary: bool,
    pub is_marker_only: bool,
    pub lines_added: u64,
    pub lines_removed: u64,
}
pub type DeletedEntry = HistoryEntry;
#[derive(Debug, Serialize)]
pub struct FileHistoryView {
    pub entries: Vec<HistoryEntry>,
    pub secret_warning: Option<String>,
}
#[derive(Debug, Clone, Serialize)]
pub enum StoreWarning {
    Quarantined { backup_dir: PathBuf, reason: String },
}
#[derive(Debug, Default, Serialize)]
pub struct CaptureReport {
    pub op_id: String,
    pub saved_files: usize,
    pub saved_bytes: u64,
    pub excluded_secrets: usize,
    pub excluded_too_large: usize,
    pub excluded_gitignored: usize,
    pub skipped_symlinks: usize,
}
#[derive(Debug, PartialEq, Eq, Serialize)]
pub enum CaptureOutcome {
    Saved(i64),
    Coalesced(i64),
    ExcludedSecret,
    ExcludedBinary,
    ExcludedTooLarge,
    Disabled,
}
#[derive(Debug, PartialEq, Eq, Serialize)]
pub enum RenameOutcome {
    Renamed(usize),
    SecretRenamed(usize),
    NoHistory,
}
#[derive(Debug, Serialize)]
pub struct RestoreReport {
    pub restored_id: i64,
    pub saved_id: Option<i64>,
    pub restored_bytes: u64,
}
#[derive(Debug, Default, Serialize)]
pub struct GcReport {
    pub removed_entries: usize,
    pub reclaimed_bytes: u64,
    pub compacted_packs: usize,
    pub removed_blobs: usize,
}
pub type PurgeReport = GcReport;
#[derive(Debug, Serialize)]
pub struct HistoryStatus {
    pub store_path: PathBuf,
    pub total_bytes: u64,
    pub binary_bytes: u64,
    pub entry_count: usize,
    pub labeled_count: usize,
    pub retention_days: u32,
    pub max_bytes: u64,
    pub binary_quota_bytes: u64,
    pub exclusions: String,
    pub warnings: Vec<StoreWarning>,
}
#[derive(Debug, Default, Serialize)]
pub struct DiffResult {
    pub unified: String,
    pub lines_added: u64,
    pub lines_removed: u64,
    pub is_binary: bool,
}
pub struct RecordRequest<'a> {
    pub worktree_key: &'a str,
    pub rel_path: &'a Path,
    pub bytes: &'a [u8],
    pub reason: HistoryReason,
    pub label: Option<&'a str>,
    pub op_id: Option<&'a str>,
    pub is_delete: bool,
}
#[derive(Debug)]
pub struct LocalHistoryStore {
    root: PathBuf,
    prefs: HistoryPrefs,
    warnings: Vec<StoreWarning>,
}

fn number(r: &rusqlite::Row, i: usize) -> rusqlite::Result<u64> {
    let n = r.get::<_, i64>(i)?;
    u64::try_from(n).map_err(|_| rusqlite::Error::IntegralValueOutOfRange(i, n))
}

#[cfg(test)]
mod preflight_tests {
    use super::*;
    use RevertExcludeReason::*;
    use RevertHistoryPreflight::*;

    #[test]
    fn policy_precedes_storage() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut env = WtEnv::empty();
        let file = root.join("config.toml");
        env.config_path = Some(file.clone());
        env.vibe_settings = Some(root.to_owned());
        env.home = Some(root.to_owned());
        let check = |path, bytes: &[u8], ignored| {
            preflight_reversible_revert(root, &env, path, bytes, ignored)
        };
        assert_eq!(check(".env", b"x", false).unwrap(), Excluded(SecretPath));
        assert_eq!(check("a", b"\0", false).unwrap(), Excluded(BinaryContent));
        assert_eq!(check("a", b"x", true).unwrap(), Excluded(IgnoredPath));
        fs::write(&file, "[history]\nenabled = false\n").unwrap();
        assert_eq!(check("a", b"x", false).unwrap(), Excluded(Disabled));
        fs::write(&file, "[history]\nmax_save_bytes = 1024\n").unwrap();
        assert_eq!(
            check("a", &[65; 1025], false).unwrap(),
            Excluded(ExceedsMaxSize {
                bytes: 1025,
                limit: 1024
            })
        );
        assert_eq!(check("a", b"x", false).unwrap(), WillCapture);
        fs::write(&file, "[history").unwrap();
        assert!(check("a", b"x", false).is_err());
        assert_eq!(fs::read_dir(root).unwrap().count(), 1);
        fs::remove_file(file).unwrap();
        capture_before_reversible_revert(root, &env, "a", b"x", "reject", "review").unwrap();
    }
}

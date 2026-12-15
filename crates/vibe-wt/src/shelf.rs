//! Private branch work, serialized with Git's index lock during destructive phases.
//! Raw filesystem writers are detected at bounded verification points, not frozen.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
mod capture;
mod idempotent;
mod index_lock;
mod restore;
mod storage;
use crate::{RepoContext, WtError, WtResult};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
use storage::*;

/// Manifest version.
/// ```
/// assert_eq!(vibe_wt::shelf::SHELF_SCHEMA_VERSION, 1);
/// ```
pub const SHELF_SCHEMA_VERSION: u32 = 1;
/// A private payload or deletion.
/// ```
/// let _ = vibe_wt::shelf::ShelfEntryKind::Deleted;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum ShelfEntryKind {
    RegularFile {
        executable: bool,
        sha256: String,
        size: u64,
    },
    Symlink {
        target: String,
        sha256: String,
    },
    Deleted,
}
/// A repository-relative layer entry.
/// ```
/// use vibe_wt::shelf::{ShelfLayerEntry, ShelfEntryKind};
/// let _ = ShelfLayerEntry { path: "a".into(), entry: ShelfEntryKind::Deleted };
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShelfLayerEntry {
    pub path: String,
    pub entry: ShelfEntryKind,
}
/// Three independently preserved layers relative to a pinned base commit.
/// ```
/// use vibe_wt::shelf::ShelfManifest;
/// assert!(serde_json::from_str::<ShelfManifest>("{}").is_err());
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShelfManifest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changelists: Option<crate::git_client::changelists::ShelfChangelistSnapshot>,
    pub schema: u32,
    pub shelf_id: String,
    pub branch: String,
    pub place_id: Option<String>,
    pub base_oid: String,
    pub created_at_ms: u64,
    pub staged_entries: Vec<ShelfLayerEntry>,
    pub working_entries: Vec<ShelfLayerEntry>,
    pub untracked_entries: Vec<ShelfLayerEntry>,
}
/// Deterministic capture boundary probes.
/// ```
/// let _ = vibe_wt::shelf::ShelfCaptureHooks::default();
/// ```
#[derive(Default)]
pub struct ShelfCaptureHooks<'a> {
    pub before_verify: Option<&'a dyn Fn()>,
    pub after_verify_before_clear: Option<&'a dyn Fn()>,
}
/// A refusal class; a refusal never applies a partial planned merge.
/// ```
/// let _ = vibe_wt::shelf::ShelfConflictKind::DestinationDirty;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ShelfConflictKind {
    DestinationDirty,
    StagedMergeConflict,
    WorkingApplyConflict,
    UntrackedCollision,
    IgnoredCollision,
    TypeCollision,
}
/// Path-specific preflight evidence.
/// ```
/// use vibe_wt::shelf::{ShelfConflict, ShelfConflictKind};
/// let _ = ShelfConflict { path: "a".into(), kind: ShelfConflictKind::TypeCollision, detail: "directory".into() };
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShelfConflict {
    pub path: String,
    pub kind: ShelfConflictKind,
    pub detail: String,
}
/// Restore result; conflicts leave both the destination and shelf intact.
/// ```
/// assert!(vibe_wt::shelf::ShelfRestoreOutcome::Applied { restored_paths: 1 }.is_applied());
/// ```
#[derive(Debug)]
pub enum ShelfRestoreOutcome {
    Applied { restored_paths: usize },
    Conflicted { conflicts: Vec<ShelfConflict> },
}
impl ShelfRestoreOutcome {
    /// Whether all layers were installed.
    /// ```
    /// assert!(vibe_wt::shelf::ShelfRestoreOutcome::Applied { restored_paths: 0 }.is_applied());
    /// ```
    pub fn is_applied(&self) -> bool {
        matches!(self, Self::Applied { .. })
    }
    /// All preflight conflicts.
    /// ```
    /// assert!(vibe_wt::shelf::ShelfRestoreOutcome::Applied { restored_paths: 0 }.conflicts().is_empty());
    /// ```
    pub fn conflicts(&self) -> &[ShelfConflict] {
        match self {
            Self::Applied { .. } => &[],
            Self::Conflicted { conflicts } => conflicts,
        }
    }
}
/// Store rooted outside the shared object database.
/// ```
/// let _ = vibe_wt::shelf::ShelfStore::new(std::path::Path::new("/repo/.git"));
/// ```
pub struct ShelfStore {
    common_dir: PathBuf,
}
impl ShelfStore {
    /// Select a repository's shared administrative directory.
    /// ```
    /// let _ = vibe_wt::shelf::ShelfStore::new(std::path::Path::new("/repo/.git"));
    /// ```
    pub fn new(common_dir: &Path) -> Self {
        Self {
            common_dir: common_dir.into(),
        }
    }
    /// Private shelf directory.
    /// ```
    /// let s = vibe_wt::shelf::ShelfStore::new(std::path::Path::new("/repo/.git"));
    /// assert!(s.shelves_dir().ends_with("vwt/shelves"));
    /// ```
    pub fn shelves_dir(&self) -> PathBuf {
        self.common_dir.join("vwt/shelves")
    }
}
fn invalid(reason: impl ToString) -> WtError {
    WtError::InvalidInput {
        field: "shelf".into(),
        reason: reason.to_string(),
    }
}
type Tree = BTreeMap<String, (String, String)>;
fn git(
    root: &Path,
    index: Option<&Path>,
    isolated: Option<(&Path, &Path)>,
    args: &[&str],
) -> WtResult<crate::GitCommandOutput> {
    let mut env = vec![];
    if let Some(p) = index {
        env.push(("GIT_INDEX_FILE", p.as_os_str()));
    }
    if let Some((objects, alternate)) = isolated {
        env.extend([
            ("GIT_OBJECT_DIRECTORY", objects.as_os_str()),
            ("GIT_ALTERNATE_OBJECT_DIRECTORIES", alternate.as_os_str()),
        ]);
    }
    let mut argv = vec![
        "--no-optional-locks",
        "-c",
        "core.fsmonitor=false",
        "-c",
        "diff.renames=false",
    ];
    argv.extend_from_slice(args);
    crate::git::run_git(root, &argv, &env, None)
}
fn checked(
    root: &Path,
    index: Option<&Path>,
    iso: Option<(&Path, &Path)>,
    args: &[&str],
) -> WtResult<Vec<u8>> {
    let out = git(root, index, iso, args)?;
    if out.success {
        Ok(out.stdout)
    } else {
        Err(WtError::Git {
            args: args.join(" "),
            stderr: String::from_utf8_lossy(&out.stderr).into(),
            code: out.status_code,
        })
    }
}
fn text(b: &[u8]) -> WtResult<&str> {
    std::str::from_utf8(b).map_err(invalid)
}
fn line(b: &[u8]) -> WtResult<String> {
    Ok(text(b)?.trim_end_matches(['\n', '\r']).into())
}
fn head(root: &Path) -> WtResult<String> {
    line(&checked(
        root,
        None,
        None,
        &["rev-parse", "--verify", "HEAD^{commit}"],
    )?)
}
fn tree(root: &Path, oid: &str, iso: Option<(&Path, &Path)>) -> WtResult<Tree> {
    let raw = checked(root, None, iso, &["ls-tree", "-r", "-z", oid])?;
    let mut result = Tree::new();
    for r in raw.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        let (meta, path) = text(r)?
            .split_once('\t')
            .ok_or_else(|| invalid("malformed tree"))?;
        relative(path)?;
        let fields: Vec<_> = meta.split(' ').collect();
        if fields.len() != 3 {
            return Err(invalid("malformed tree metadata"));
        }
        result.insert(path.into(), (fields[0].into(), fields[2].into()));
    }
    Ok(result)
}

use sha2::{Digest, Sha256};
fn digest(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}
fn meta(p: &Path) -> WtResult<Option<fs::Metadata>> {
    match fs::symlink_metadata(p) {
        Ok(m) => Ok(Some(m)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(WtError::io(p, e)),
    }
}

//! Private branch work, serialized with Git's index lock during destructive phases.
//! Raw filesystem writers are detected at bounded verification points, not frozen.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
mod capture;
mod git_stash;
mod idempotent;
mod index_lock;
mod restore;
mod selective;
mod storage;
use crate::{RepoContext, WtError, WtResult};
pub use git_stash::*;
pub use selective::*;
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

fn selected_context(path: &Path) -> WtResult<(RepoContext, PathBuf)> {
    let repo = RepoContext::discover(path)?;
    let root = repo
        .worktree_root
        .clone()
        .ok_or_else(|| invalid("working tree required"))?;
    Ok((repo, root))
}
fn selected_place(repo: &RepoContext, root: &Path) -> WtResult<String> {
    let family = crate::family::FamilyStore::new(&repo.git_common_dir).read()?;
    if let Some(p) = family.places.values().find(|p| Path::new(&p.path) == root) {
        return Ok(p.id.clone());
    }
    let admin = crate::ops_remove::gates::resolve_worktree_git_dir(repo, root)?;
    if admin == repo.git_common_dir {
        return Ok("wt0".into());
    }
    Ok(admin
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| invalid("missing checkout identity"))?
        .into())
}
fn no_unmerged(root: &Path) -> WtResult<()> {
    if !checked(root, None, None, &["ls-files", "--unmerged", "-z"])?.is_empty() {
        return Err(invalid("unmerged index unsupported"));
    }
    Ok(())
}
fn entry_mode(e: &ShelfEntryKind) -> Option<&'static str> {
    match e {
        ShelfEntryKind::Deleted => None,
        ShelfEntryKind::Symlink { .. } => Some("120000"),
        ShelfEntryKind::RegularFile {
            executable: true, ..
        } => Some("100755"),
        _ => Some("100644"),
    }
}
fn store_disk(dir: &Path, e: &ShelfEntryKind, bytes: &[u8]) -> WtResult<ShelfEntryKind> {
    match entry_mode(e) {
        Some(mode) => put(dir, mode, bytes),
        None => Ok(ShelfEntryKind::Deleted),
    }
}
fn tree_bytes(
    root: &Path,
    item: Option<&(String, String)>,
    iso: Option<(&Path, &Path)>,
) -> WtResult<(ShelfEntryKind, Vec<u8>)> {
    if let Some((mode, oid)) = item {
        let b = checked(root, None, iso, &["cat-file", "blob", oid])?;
        Ok((entry(mode, &b)?, b))
    } else {
        Ok((ShelfEntryKind::Deleted, vec![]))
    }
}
// Every regular-file replacement is prepared and synced beside the destination.
fn atomic_selected_file(root: &Path, path: &str, e: &ShelfEntryKind, bytes: &[u8]) -> WtResult<()> {
    use std::io::Write;
    parents(root, path)?;
    let target = root.join(path);
    if meta(&target)?.is_some_and(|m| m.is_dir()) {
        return Err(invalid("directory collision"));
    }
    let parent = target.parent().ok_or_else(|| invalid("missing parent"))?;
    if matches!(e, ShelfEntryKind::Deleted) {
        if meta(&target)?.is_some() {
            fs::remove_file(&target).map_err(|e| WtError::io(&target, e))?;
        }
        return if parent.exists() {
            sync_dir(parent)
        } else {
            Ok(())
        };
    }
    let mut current = root.to_owned();
    for c in Path::new(path)
        .parent()
        .into_iter()
        .flat_map(Path::components)
    {
        current.push(c);
        directory(&current)?;
    }
    let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(|e| WtError::io(parent, e))?;
    match e {
        ShelfEntryKind::RegularFile { executable, .. } => {
            temp.write_all(bytes)
                .map_err(|e| WtError::io(temp.path(), e))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                temp.as_file()
                    .set_permissions(fs::Permissions::from_mode(if *executable {
                        0o755
                    } else {
                        0o644
                    }))
                    .map_err(|e| WtError::io(temp.path(), e))?;
            }
            #[cfg(not(unix))]
            let _ = executable;
            temp.as_file()
                .sync_all()
                .map_err(|e| WtError::io(temp.path(), e))?;
            temp.persist(&target)
                .map_err(|e| WtError::io(&target, e.error))?;
        }
        ShelfEntryKind::Symlink { target: link, .. } => {
            let temp = temp.into_temp_path();
            fs::remove_file(&temp).map_err(|e| WtError::io(&temp, e))?;
            #[cfg(unix)]
            std::os::unix::fs::symlink(link, &temp).map_err(|e| WtError::io(&temp, e))?;
            #[cfg(windows)]
            std::os::windows::fs::symlink_file(link, &temp).map_err(|e| WtError::io(&temp, e))?;
            fs::rename(&temp, &target).map_err(|e| WtError::io(&target, e))?;
        }
        ShelfEntryKind::Deleted => unreachable!(),
    }
    sync_dir(parent)
}
fn manifest_paths(m: &ShelfManifest) -> std::collections::BTreeSet<String> {
    m.staged_entries
        .iter()
        .chain(&m.working_entries)
        .chain(&m.untracked_entries)
        .map(|e| e.path.clone())
        .collect()
}
fn filter_manifest(m: &mut ShelfManifest, paths: &std::collections::BTreeSet<String>) {
    for layer in [
        &mut m.staged_entries,
        &mut m.working_entries,
        &mut m.untracked_entries,
    ] {
        layer.retain(|e| paths.contains(&e.path));
    }
    if let Some(s) = &mut m.changelists {
        for l in &mut s.lists {
            l.paths.retain(|p| paths.contains(p));
        }
    }
}
fn merge_selected_changelists(repo: &RepoContext, root: &Path, m: &ShelfManifest) -> WtResult<()> {
    let Some(snap) = &m.changelists else {
        return Ok(());
    };
    let place = selected_place(repo, root)?;
    let store = crate::git_client::ChangelistStore::new(&repo.git_common_dir);
    for list in snap.lists.iter().filter(|l| !l.paths.is_empty()) {
        let current = store.read_place(&place)?;
        let id = match current
            .lists
            .iter()
            .find(|l| l.id == list.id || l.name.eq_ignore_ascii_case(&list.name))
        {
            Some(l) => l.id.clone(),
            None => store.create(&place, &list.name)?.id,
        };
        store.move_paths(&place, &id, &list.paths)?;
    }
    Ok(())
}
fn save_residual(store: &ShelfStore, m: &ShelfManifest) -> WtResult<()> {
    use std::io::Write;
    let dir = store.shelves_dir().join(&m.shelf_id);
    let mut temp = tempfile::NamedTempFile::new_in(&dir).map_err(|e| WtError::io(&dir, e))?;
    temp.write_all(&serde_json::to_vec(m).map_err(invalid)?)
        .and_then(|_| temp.as_file().sync_all())
        .map_err(|e| WtError::io(temp.path(), e))?;
    let path = dir.join("manifest.json");
    temp.persist(&path)
        .map_err(|e| WtError::io(&path, e.error))?;
    sync_dir(&dir)
}

use crate::git::audit::without_preview_writes;
use crate::lease::{acquire_mutation_lease_guard, ensure_unleased_strict_readonly};
/// Inspect saved payloads without creating locks, metadata, or Git objects.
/// ```
/// let _ = vibe_wt::shelf::inspect_shelf_preview;
/// ```
pub fn inspect_shelf_preview(common_dir: &Path, shelf_id: &str) -> WtResult<Vec<ShelfPreviewFile>> {
    without_preview_writes(|| {
        let store = ShelfStore::new(common_dir);
        let m = store.read_manifest(shelf_id)?;
        let dir = store.shelves_dir().join(shelf_id);
        let base = tree(common_dir, &m.base_oid, None)?;
        let mut out = vec![];
        for (layer, entries) in [
            ("staged", &m.staged_entries),
            ("working", &m.working_entries),
            ("untracked", &m.untracked_entries),
        ] {
            for e in entries {
                let diff_text =
                    if crate::ops_trash::is_protected_secret_or_config_path(Path::new(&e.path)) {
                        "[protected]".into()
                    } else {
                        let b = blob(&dir, &e.entry)?;
                        let (_, a) = tree_bytes(common_dir, base.get(&e.path), None)?;
                        if a.contains(&0) || b.contains(&0) {
                            "[binary]".into()
                        } else {
                            format!(
                                "--- a/{}\n+++ b/{}\n{}{}",
                                e.path,
                                e.path,
                                String::from_utf8_lossy(&a)
                                    .lines()
                                    .map(|l| format!("-{l}\n"))
                                    .collect::<String>(),
                                String::from_utf8_lossy(&b)
                                    .lines()
                                    .map(|l| format!("+{l}\n"))
                                    .collect::<String>()
                            )
                        }
                    };
                out.push(ShelfPreviewFile {
                    rel_path: e.path.clone(),
                    layer: layer.into(),
                    diff_text,
                });
            }
        }
        Ok(out)
    })
}
/// Delete a private shelf under mutation exclusion, or validate without writes.
/// ```
/// let _ = vibe_wt::shelf::delete_shelf_safe;
/// ```
pub fn delete_shelf_safe(worktree_root: &Path, shelf_id: &str, dry_run: bool) -> WtResult<()> {
    if dry_run {
        return without_preview_writes(|| {
            let (repo, root) = selected_context(worktree_root)?;
            ensure_unleased_strict_readonly(&repo.git_common_dir, &root, "retry shelf delete")?;
            ShelfStore::new(&repo.git_common_dir).read_manifest(shelf_id)?;
            Ok(())
        });
    }
    let (repo, root) = selected_context(worktree_root)?;
    let _lease = acquire_mutation_lease_guard(&repo.git_common_dir, &root, "retry shelf delete")?;
    ShelfStore::new(&repo.git_common_dir).drop_shelf(&repo, shelf_id)
}

/// Capture policy; local changes are removed unless explicitly retained.
/// ```
/// assert!(!vibe_wt::shelf::ShelveSelectedOptions::default().dry_run);
/// ```
#[derive(Debug, Clone, Default)]
pub struct ShelveSelectedOptions {
    pub title: Option<String>,
    pub keep_local: bool,
    pub dry_run: bool,
}
/// Selected paths and the published recovery identifier, if any.
/// ```
/// let _: Option<vibe_wt::shelf::SelectiveShelfReport> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SelectiveShelfReport {
    pub shelf_id: Option<String>,
    pub title: Option<String>,
    pub shelved_paths: Vec<String>,
    pub partial_paths: Vec<String>,
    pub keep_local: bool,
    pub dry_run: bool,
}
/// Restore a subset, optionally retaining its saved payload.
/// ```
/// assert!(vibe_wt::shelf::UnshelveSelectedOptions::default().paths.is_none());
/// ```
#[derive(Debug, Clone, Default)]
pub struct UnshelveSelectedOptions {
    pub paths: Option<Vec<String>>,
    pub keep_shelf: bool,
    pub dry_run: bool,
}
/// Secret-masked, readable preview of one saved layer.
/// ```
/// let _: Option<vibe_wt::shelf::ShelfPreviewFile> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ShelfPreviewFile {
    pub rel_path: String,
    pub layer: String,
    pub diff_text: String,
}

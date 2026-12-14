//! No-follow / junction-safe tree deletion and serialized single-drainer trash staging.
//!
//! Deletion invariants:
//! - [`remove_tree_nofollow`] inspects `symlink_metadata()` on every entry BEFORE
//!   recursing and NEVER follows POSIX symlinks or Windows NTFS junctions at the
//!   root or at any descendant.
//! - [`stage_to_trash`] atomically moves a worktree into `<common>/vwt/trash/<reg_id>-<epoch>`
//!   and optionally leaves an empty placeholder directory when removing the current
//!   worktree so the parent shell's `$PWD` survives until `cd` runs.
//! - [`drain_trash`] serializes recursive deletion under `<common>/vwt/trash.lock`
//!   so at most one background drainer executes at a time.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

mod background;
mod cache_evict;
mod stage;
use crate::{lock_guard::refused, ops_promote::journal};
pub use cache_evict::*;
pub(crate) use cache_evict::{ActualEvictionOutcome, evict_confirmed_caches_in_staged_dir};
pub use stage::*;
pub(crate) mod ledger;
mod nofollow;
mod volume;
pub use ledger::{recover_crashed_staged_trash, trash_empty, trash_status};

use std::env;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::error::{WtError, WtResult};
use crate::git::INHERITED_GIT_PATH_VARS;

pub use nofollow::remove_tree_nofollow;

use vibe_reflink::is_symlink_or_junction;

/// Receipt produced by [`stage_to_trash`].
///
/// ```
/// use std::path::PathBuf;
/// use vibe_wt::ops_trash::StagedTrash;
///
/// let staged = StagedTrash {
///     staged_path: PathBuf::from("/repo/.git/vwt/trash/wt-1"),
///     placeholder_path: None,
///     removed_in_place: false,
/// };
/// assert!(!staged.removed_in_place);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct StagedTrash {
    /// Destination path inside `<common>/vwt/trash/` (or original path if removed in place).
    pub staged_path: PathBuf,
    /// Optional empty placeholder directory left at the former worktree path.
    pub placeholder_path: Option<PathBuf>,
    /// True when cross-filesystem staging fell back to immediate no-follow removal.
    pub removed_in_place: bool,
}

/// Summary returned by [`drain_trash`] and [`drain_trash_with_placeholder`].
///
/// ```
/// use vibe_wt::ops_trash::DrainReport;
///
/// let report = DrainReport::default();
/// assert_eq!(report.removed_entries, 0);
/// assert!(!report.already_running);
/// ```
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct DrainReport {
    /// Number of staged trash entries deleted by this drainer.
    pub removed_entries: usize,
    /// True when another drainer already held `<common>/vwt/trash.lock`.
    pub already_running: bool,
    /// True when a current-worktree empty placeholder directory was removed.
    pub placeholder_removed: bool,
}

/// Return `<git_common_dir>/vwt/trash`.
///
/// ```
/// use std::path::Path;
/// use vibe_wt::ops_trash::trash_root;
///
/// assert_eq!(trash_root(Path::new("/repo/.git")), Path::new("/repo/.git/vwt/trash"));
/// ```
#[must_use]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn trash_root(git_common_dir: &Path) -> PathBuf {
    git_common_dir.join("vwt").join("trash")
}

/// Return `<git_common_dir>/vwt/trash.lock`.
///
/// ```
/// use std::path::Path;
/// use vibe_wt::ops_trash::trash_lock_path;
///
/// assert_eq!(
///     trash_lock_path(Path::new("/repo/.git")),
///     Path::new("/repo/.git/vwt/trash.lock")
/// );
/// ```
#[must_use]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn trash_lock_path(git_common_dir: &Path) -> PathBuf {
    git_common_dir.join("vwt").join("trash.lock")
}

/// Atomically rename `worktree_path` into `<git_common_dir>/vwt/trash/<reg_id>-<epoch>`.
///
/// When `leave_placeholder` is `true`, creates an empty directory at
/// `worktree_path` immediately after rename so an active shell's `$PWD` remains
/// valid until the `VWT_DIRECTIVE_CD_FILE` target takes effect.
///
/// ```
/// use vibe_wt::ops_trash::{drain_trash, stage_to_trash};
///
/// let dir = tempfile::tempdir().unwrap();
/// let common = dir.path().join(".git");
/// let wt = dir.path().join("wt-feat");
/// std::fs::create_dir_all(&common).unwrap();
/// std::fs::create_dir_all(&wt).unwrap();
/// std::fs::write(wt.join("a.txt"), "hello").unwrap();
/// let staged = stage_to_trash(&common, &wt, "feat", false).unwrap();
/// assert!(!wt.exists());
/// assert!(staged.staged_path.exists());
/// let drained = drain_trash(&common, true).unwrap();
/// assert_eq!(drained.removed_entries, 1);
/// assert!(!staged.staged_path.exists());
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn stage_to_trash(
    git_common_dir: &Path,
    worktree_path: &Path,
    reg_id: &str,
    leave_placeholder: bool,
) -> WtResult<StagedTrash> {
    stage_worktree_with_options(
        git_common_dir,
        worktree_path,
        reg_id,
        &TrashStageOptions {
            retention: None,
            leave_placeholder,
            ..Default::default()
        },
    )
}
fn rename_payload(worktree_path: &Path, staged_path: &Path) -> io::Result<()> {
    let rename = || fs::rename(worktree_path, staged_path);
    let result = rename();
    // Scanners may briefly hold a handle without FILE_SHARE_DELETE. Never
    // fall back to deletion for these errors; return the last rename error.
    #[cfg(windows)]
    let result = {
        let mut result = result;
        for _ in 0..5 {
            if !result.as_ref().is_err_and(|err| {
                err.kind() == io::ErrorKind::PermissionDenied || err.raw_os_error() == Some(32)
            }) {
                break;
            }
            thread::sleep(Duration::from_millis(50));
            result = rename();
        }
        result
    };
    result
}

/// Drain `<git_common_dir>/vwt/trash/` under exclusive single-drainer lock
/// `<git_common_dir>/vwt/trash.lock`.
///
/// When `blocking = false` and another drainer holds the lock, returns
/// immediately with `already_running = true`.
///
/// ```
/// use vibe_wt::ops_trash::drain_trash;
///
/// let dir = tempfile::tempdir().unwrap();
/// let report = drain_trash(dir.path(), true).unwrap();
/// assert_eq!(report.removed_entries, 0);
/// assert!(!report.already_running);
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn drain_trash(git_common_dir: &Path, blocking: bool) -> WtResult<DrainReport> {
    drain_trash_with_placeholder(git_common_dir, blocking, None)
}

/// Drain `<git_common_dir>/vwt/trash/` under `<git_common_dir>/vwt/trash.lock`,
/// also attempting delayed `rmdir` on an optional empty placeholder directory.
///
/// ```
/// use vibe_wt::ops_trash::drain_trash_with_placeholder;
///
/// let dir = tempfile::tempdir().unwrap();
/// let placeholder = dir.path().join("empty-placeholder");
/// std::fs::create_dir_all(&placeholder).unwrap();
/// let report = drain_trash_with_placeholder(dir.path(), true, Some(&placeholder)).unwrap();
/// assert!(report.placeholder_removed);
/// assert!(!placeholder.exists());
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn drain_trash_with_placeholder(
    git_common_dir: &Path,
    blocking: bool,
    placeholder: Option<&Path>,
) -> WtResult<DrainReport> {
    let lock_path = trash_lock_path(git_common_dir);
    let _guard = match acquire_trash_lock(&lock_path, blocking)? {
        Some(guard) => guard,
        None => {
            let placeholder_removed = try_remove_empty_placeholder(placeholder);
            return Ok(DrainReport {
                removed_entries: 0,
                already_running: true,
                placeholder_removed,
            });
        }
    };

    let summary = ledger::drain(git_common_dir, blocking, false)?;
    let removed_entries = summary["removed_entries"].as_u64().unwrap_or(0) as usize;
    let placeholder_removed = try_remove_empty_placeholder(placeholder);

    Ok(DrainReport {
        removed_entries,
        already_running: summary["already_running"].as_bool().unwrap_or(false),
        placeholder_removed,
    })
}

/// Spawn a detached background `vwt internal _drain-trash` child process.
///
/// Returns `Ok(true)` if the detached drainer was launched, or `Ok(false)` if
/// the current executable cannot be invoked as `vwt` (e.g. inside unit tests
/// where callers fall back to synchronous [`drain_trash`]).
///
/// ```
/// use vibe_wt::ops_trash::spawn_background_drain;
///
/// let dir = tempfile::tempdir().unwrap();
/// let _launched = spawn_background_drain(dir.path(), None).unwrap();
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn spawn_background_drain(git_common_dir: &Path, placeholder: Option<&Path>) -> WtResult<bool> {
    let Ok(exe) = env::current_exe() else {
        return Ok(false);
    };
    let is_vwt_bin = exe
        .file_stem()
        .and_then(|s| s.to_str())
        .is_some_and(|stem| stem == "vwt" || stem == "vibe");
    if !is_vwt_bin {
        return Ok(false);
    }

    let mut cmd = Command::new(&exe);
    if exe
        .file_stem()
        .and_then(|s| s.to_str())
        .is_some_and(|stem| stem == "vibe")
    {
        cmd.arg("wt");
    }
    cmd.args(["internal", "_drain-trash", "--git-common-dir"])
        .arg(git_common_dir);
    if let Some(ph) = placeholder {
        cmd.arg("--placeholder").arg(ph);
    }
    for var in INHERITED_GIT_PATH_VARS {
        cmd.env_remove(var);
    }
    cmd.current_dir(git_common_dir);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x00000008 | 0x00000200);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    match cmd.spawn() {
        Ok(_child) => Ok(true),
        Err(_) => Ok(false),
    }
}

fn try_remove_empty_placeholder(placeholder: Option<&Path>) -> bool {
    let Some(ph) = placeholder else {
        return false;
    };
    for attempt in 0..4 {
        if attempt > 0 {
            thread::sleep(Duration::from_millis(75));
        }
        let Ok(meta) = fs::symlink_metadata(ph) else {
            return true;
        };
        if is_symlink_or_junction(&meta) || !meta.is_dir() {
            return false;
        }
        match fs::remove_dir(ph) {
            Ok(()) => return true,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return true,
            Err(_) => {}
        }
    }
    false
}

fn allocate_unique_trash_id(root: &Path, reg_id: &str) -> String {
    let safe_id: String = reg_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let prefix = if safe_id.trim_matches('-').is_empty() {
        "wt"
    } else {
        safe_id.trim_matches('-')
    };
    let epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id();
    for seq in 0u32..10_000 {
        let name = if seq == 0 {
            format!("{prefix}-{epoch}-{pid}")
        } else {
            format!("{prefix}-{epoch}-{pid}-{seq}")
        };
        let candidate = root.join(&name);
        if fs::symlink_metadata(&candidate).is_err() {
            return name;
        }
    }
    format!("{prefix}-{epoch}-{pid}-fallback")
}

fn acquire_trash_lock(lock_path: &Path, blocking: bool) -> WtResult<Option<TrashLockGuard>> {
    if let Some(parent) = lock_path.parent() {
        fs::create_dir_all(parent).map_err(|err| WtError::io(parent, err))?;
    }
    let file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(lock_path)
        .map_err(|err| WtError::TrashLock {
            path: lock_path.to_path_buf(),
            source: err,
        })?;
    if blocking {
        file.lock().map_err(|err| WtError::TrashLock {
            path: lock_path.to_path_buf(),
            source: err,
        })?;
        Ok(Some(TrashLockGuard(file)))
    } else {
        match file.try_lock() {
            Ok(()) => Ok(Some(TrashLockGuard(file))),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(source)) => Err(WtError::TrashLock {
                path: lock_path.to_path_buf(),
                source,
            }),
        }
    }
}

#[derive(Debug)]
struct TrashLockGuard(File);

impl Drop for TrashLockGuard {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

fn is_cross_device_error(err: &io::Error) -> bool {
    if err.kind() == io::ErrorKind::CrossesDevices {
        return true;
    }
    #[cfg(unix)]
    {
        err.raw_os_error() == Some(18)
    }
    #[cfg(windows)]
    {
        err.raw_os_error() == Some(17)
    }
    #[cfg(not(any(unix, windows)))]
    {
        false
    }
}

use nofollow::open_regular;
fn sibling_root(source: &Path) -> WtResult<PathBuf> {
    if !source.is_absolute()
        || source
            .to_string_lossy()
            .split(std::path::is_separator)
            .any(|s| matches!(s, "." | ".."))
    {
        return Err(refused(source, "unsafe sibling path"));
    }
    let parent = source
        .parent()
        .ok_or_else(|| refused(source, "missing parent"))?;
    for a in parent.ancestors().collect::<Vec<_>>().into_iter().rev() {
        ledger::dir_identity(a)?;
    }
    Ok(parent.join(".vwt-trash"))
}
fn owner_stamp(common: &Path, r: &ledger::Record) -> WtResult<serde_json::Value> {
    Ok(
        serde_json::json!({"common_identity":ledger::dir_identity(common)?,"id":r.id,"source_identity":r.identity}),
    )
}
fn derived_payload(common: &Path, r: &ledger::Record) -> WtResult<PathBuf> {
    let key = ledger::id(Path::new(&r.id))?;
    if !r.sibling_parent_trash {
        return Ok(trash_root(common).join(key));
    }
    let root = sibling_root(&r.source)?;
    ledger::dir_identity(&root)?;
    let container = root.join(key);
    ledger::dir_identity(&container)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if fs::symlink_metadata(&container)
            .map_err(|e| WtError::io(&container, e))?
            .permissions()
            .mode()
            & 0o7777
            != 0o700
        {
            return Err(refused(&container, "invalid container mode"));
        }
    }
    Ok(container.join("payload"))
}
fn validate_staged_payload(common: &Path, r: &ledger::Record) -> WtResult<PathBuf> {
    let payload = derived_payload(common, r)?;
    if r.sibling_parent_trash {
        let owner = payload.with_file_name("owner.json");
        if ledger::file_identity_nofollow(&owner)?.2 > 4096
            || serde_json::from_reader::<_, serde_json::Value>(open_regular(&owner, false, None)?)
                .map_err(|e| refused(&owner, e.to_string()))?
                != owner_stamp(common, r)?
        {
            return Err(refused(&owner, "invalid owner"));
        }
    }
    if ledger::dir_identity(&payload)? != r.identity {
        return Err(refused(&payload, "replaced trash entry; not removed"));
    }
    Ok(payload)
}

mod restore;
mod restore_tx;
pub(crate) use ledger::read_verified_regular_nofollow;
pub use restore::{
    TrashRestoreFailpoint, TrashRestoreReport, trash_restore, trash_restore_with_failpoint,
};
pub(crate) type WrittenFileToken = Result<((u64, u64, u64), Vec<u8>), String>;
pub(crate) fn open_regular_nofollow(p: &Path, write: bool, create: Option<bool>) -> WtResult<File> {
    open_regular(p, write, create)
}
pub(crate) fn dir_identity_nofollow(p: &Path) -> WtResult<(u64, u64)> {
    ledger::dir_identity(p)
}
pub(crate) fn handle_identity(f: &File, p: &Path) -> WtResult<(u64, u64, u64)> {
    ledger::handle_identity(f, p)
}
pub(crate) use ledger::file_identity_nofollow;
pub(crate) use restore::write_tracked_regular_file;

pub(crate) use restore::{
    TrashNodeDisposition, UndoTrashLockProbe, ValidatedUndoTrashToken,
    classify_undo_trash_id_readonly, inspect_or_reconcile_undo_trash_under_lock,
    preflight_undo_trash_token_readonly, trash_restore_with_held_leases,
};
fn verify_staging_payload_absent_nofollow(common: &Path, r: &ledger::Record) -> WtResult<bool> {
    let key = ledger::id(Path::new(&r.id))?;
    let dirs = if r.sibling_parent_trash {
        let root = sibling_root(&r.source)?;
        [root.clone(), root.join(key)]
    } else {
        [common.join("vwt"), trash_root(common)]
    };
    for d in dirs {
        if restore::absent(&d) {
            return Ok(true);
        }
        ledger::dir_identity(&d)?;
    }
    let p = derived_payload(common, r)?;
    match fs::symlink_metadata(&p) {
        Ok(_) => Ok(false),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(true),
        Err(e) => Err(WtError::io(p, e)),
    }
}

fn undo_volumes(c: &Path, r: &ledger::Record, missing: bool) -> WtResult<impl Drop> {
    let mut paths = vec![
        c.to_owned(),
        r.source
            .parent()
            .ok_or_else(|| refused(c, "missing parent"))?
            .to_owned(),
    ];
    if !missing {
        paths.push(derived_payload(c, r)?)
    } else if r.sibling_parent_trash {
        paths.push(sibling_root(&r.source)?)
    }
    if !restore::absent(&r.source) {
        ledger::dir_identity(&r.source)?;
        paths.push(r.source.clone());
    }
    let mut reps = std::collections::BTreeMap::new();
    for p in paths {
        reps.insert(
            vibe_reflink::volume_id(&p)
                .map_err(|e| refused(&p, e.to_string()))?
                .raw(),
            p,
        );
    }
    let mut guards = Vec::new();
    for p in reps.values() {
        guards.push(volume::acquire(p, true)?.ok_or_else(|| refused(p, "volume locked"))?)
    }
    Ok(guards)
}

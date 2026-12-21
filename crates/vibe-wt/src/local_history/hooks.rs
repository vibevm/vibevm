#![deny(unsafe_code)]
//! Mutation snapshots. Partial reverts require a verified revision.
use super::*;
use crate::git::{INHERITED_GIT_PATH_VARS, canonicalize_with_parents};
use std::{collections::BTreeSet, process::Command};

fn open_repo_store(git_common_dir: &Path, env: &WtEnv) -> Option<LocalHistoryStore> {
    // Missing config gets defaults; malformed config must not override an opt-out.
    let prefs = crate::config::load_user_prefs(env).ok()?.history;
    if !prefs.enabled {
        return None;
    }
    LocalHistoryStore::open_git(git_common_dir, prefs).ok()
}

fn key(root: &Path) -> String {
    canonicalize_with_parents(root)
        .to_string_lossy()
        .into_owned()
}

// Pin each ancestor on Linux, as in tree capture. Never descend through links.
struct Directory {
    path: PathBuf,
    #[cfg(target_os = "linux")]
    _handle: File,
}
impl Directory {
    fn open(path: &Path) -> Option<Self> {
        #[cfg(target_os = "linux")]
        {
            use std::os::{fd::AsRawFd, unix::fs::OpenOptionsExt};
            let file = OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY)
                .open(path)
                .ok()?;
            Some(Self {
                path: format!("/proc/self/fd/{}", file.as_raw_fd()).into(),
                _handle: file,
            })
        }
        #[cfg(not(target_os = "linux"))]
        {
            let meta = fs::symlink_metadata(path).ok()?;
            #[cfg(windows)]
            if std::os::windows::fs::MetadataExt::file_attributes(&meta) & 0x400 != 0 {
                return None; // reparse point
            }
            meta.is_dir().then(|| Self { path: path.into() })
        }
    }
    fn parent(root: &Path, rel: &Path) -> Option<Self> {
        let mut dir = Self::open(root)?;
        for part in rel.parent()? {
            dir = Self::open(&dir.path.join(part))?;
        }
        Some(dir)
    }
}

/// Verified Local History revision; `revision_id` is an explicit `id:N` selector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapturedRevert {
    pub revision_id: String,
    pub rel_path: String,
    pub worktree_key: String,
    pub store_is_git: bool,
}

/// Stable selector for undo, independent of subsequent timeline positions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevertReceipt {
    pub revision_id: String,
    pub rel_path: String,
    pub worktree_key: String,
}

fn revert_store(root: &Path, env: &WtEnv) -> WtResult<(LocalHistoryStore, bool)> {
    let prefs = crate::config::load_user_prefs(env)?.history;
    if !prefs.enabled {
        return Err(invalid(
            "Local History disabled; set enabled = true under [history]",
        ));
    }
    match crate::git::audit::without_preview_writes(|| crate::RepoContext::discover(root)) {
        Ok(repo) => Ok((
            LocalHistoryStore::open_git(&repo.git_common_dir, prefs)?,
            true,
        )),
        Err(WtError::NotAGitRepo { .. })
            if !root
                .join(".git")
                .try_exists()
                .map_err(|e| WtError::io(root, e))? =>
        {
            Ok((LocalHistoryStore::open_nogit(env, prefs)?, false))
        }
        Err(e) => Err(e),
    }
}

fn revert_path(rel: &str) -> WtResult<&Path> {
    let path = Path::new(rel);
    if store::path_text(path)? != rel || rel.contains(':') || !eligible(path) {
        return Err(invalid(
            "unsafe or excluded secret path; choose a non-secret regular file",
        ));
    }
    Ok(path)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevertExcludeReason {
    Disabled,
    SecretPath,
    BinaryContent,
    ExceedsMaxSize { bytes: usize, limit: usize },
    IgnoredPath,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevertHistoryPreflight {
    WillCapture,
    Excluded(RevertExcludeReason),
}

/// Policy only: never open a store or turn storage failures into consent.
pub fn preflight_reversible_revert(
    worktree_root: &Path,
    env: &WtEnv,
    rel_path: &str,
    before_bytes: &[u8],
    ignored_by_prefs: bool,
) -> WtResult<RevertHistoryPreflight> {
    use RevertExcludeReason::*;
    use RevertHistoryPreflight::*;
    let prefs = crate::config::load_user_prefs(env)?.history;
    if is_secret_path(Path::new(rel_path)) {
        return Ok(Excluded(SecretPath));
    }
    revert_path(rel_path)?;
    if !fs::metadata(worktree_root)
        .map_err(|e| WtError::io(worktree_root, e))?
        .is_dir()
    {
        return Err(invalid("expected a worktree directory"));
    }
    Ok(if !prefs.enabled {
        Excluded(Disabled)
    } else if is_binary_head(before_bytes) {
        Excluded(BinaryContent)
    } else if before_bytes.len() as u64 > prefs.max_save_bytes {
        Excluded(ExceedsMaxSize {
            bytes: before_bytes.len(),
            limit: prefs.max_save_bytes as usize,
        })
    } else if ignored_by_prefs {
        Excluded(IgnoredPath)
    } else {
        WillCapture
    })
}

/// Require an independently readable snapshot, never a marker or best-effort save.
pub fn capture_before_reversible_revert(
    worktree_root: &Path,
    env: &WtEnv,
    rel_path: &str,
    before_bytes: &[u8],
    label: &str,
    op_id: &str,
) -> WtResult<CapturedRevert> {
    let capture = || {
        let rel = revert_path(rel_path)?;
        let (store, store_is_git) = revert_store(worktree_root, env)?;
        let worktree_key = key(worktree_root);
        let outcome = store.record_bytes(RecordRequest {
            worktree_key: &worktree_key,
            rel_path: rel,
            bytes: before_bytes,
            reason: HistoryReason::BeforeRollback,
            label: Some(label),
            op_id: Some(op_id),
            is_delete: false,
        })?;
        let id = match outcome {
            CaptureOutcome::Saved(id) => id,
            CaptureOutcome::ExcludedBinary => {
                return Err(invalid("binary file excluded; select a text file"));
            }
            CaptureOutcome::ExcludedTooLarge => {
                return Err(invalid("file too large; increase history.max_save_bytes"));
            }
            other => return Err(invalid(format!("no new revision: {other:?}"))),
        };
        let revision_id = format!("id:{id}");
        let (_, saved) = store.show_revision(&worktree_key, rel, &revision_id)?;
        if saved != before_bytes {
            return Err(invalid("revision verification failed"));
        }
        Ok(CapturedRevert {
            revision_id,
            rel_path: rel_path.into(),
            worktree_key,
            store_is_git,
        })
    };
    capture().map_err(|e| invalid(format!("Revert cancelled: Local History snapshot failed for {rel_path}: {e}. Check history settings, disk space and write permissions, then retry.")))
}

fn check_current(path: &Path, expected: &[u8]) -> WtResult<fs::Permissions> {
    let file = schema::regular(path, OpenOptions::new().read(true))?;
    let permissions = file
        .metadata()
        .map_err(|e| WtError::io(path, e))?
        .permissions();
    let mut bytes = Vec::new();
    file.take(expected.len() as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| WtError::io(path, e))?;
    if bytes != expected {
        return Err(invalid(
            "Revert cancelled: file changed since diff; refresh the diff and retry",
        ));
    }
    Ok(permissions)
}

/// Replace only the inspected version, after a durable Local History capture.
pub fn revert_hunk_or_lines_reversible(
    worktree_root: &Path,
    env: &WtEnv,
    rel_path: &str,
    expected_before_bytes: &[u8],
    after_bytes: &[u8],
    label: &str,
) -> WtResult<RevertReceipt> {
    let saved = replace_checked(
        worktree_root,
        rel_path,
        expected_before_bytes,
        after_bytes,
        || {
            if after_bytes.len() as u64
        > crate::config::load_user_prefs(env).map_err(|e| invalid(format!("Revert cancelled: cannot load Local History settings: {e}; check the user configuration")))?
            .history
            .max_delete_binary_bytes
    {
        return Err(invalid(
            "Revert cancelled: undo would exceed Local History limits; increase history.max_delete_binary_bytes",
        ));
    }
            capture_before_reversible_revert(
                worktree_root,
                env,
                rel_path,
                expected_before_bytes,
                label,
                &crate::ops_journal::next_op_id(),
            )
        },
    )?;
    Ok(RevertReceipt {
        revision_id: saved.revision_id,
        rel_path: saved.rel_path,
        worktree_key: saved.worktree_key,
    })
}

/// Only for an explicitly confirmed, irreversible selection. A failed backup
/// or a settings change must never silently become consent to skip capture.
pub fn revert_hunk_or_lines_unbacked_confirmed(
    worktree_root: &Path,
    env: &WtEnv,
    rel_path: &str,
    expected_before_bytes: &[u8],
    after_bytes: &[u8],
) -> WtResult<()> {
    replace_checked(
        worktree_root,
        rel_path,
        expected_before_bytes,
        after_bytes,
        || {
            if crate::config::load_user_prefs(env)?.history.enabled {
                return Err(invalid("Local History settings changed; refresh the diff"));
            }
            Ok(())
        },
    )
}

fn replace_checked<T>(
    worktree_root: &Path,
    rel_path: &str,
    expected_before_bytes: &[u8],
    after_bytes: &[u8],
    before_write: impl FnOnce() -> WtResult<T>,
) -> WtResult<T> {
    let rel = revert_path(rel_path)?;
    let parent = Directory::parent(worktree_root, rel).ok_or_else(|| {
        invalid("Revert cancelled: missing or symlinked directory; refresh the diff")
    })?;
    let path = parent
        .path
        .join(rel.file_name().ok_or_else(|| invalid("missing filename"))?);
    let permissions = check_current(&path, expected_before_bytes)?;
    let saved = before_write()?;
    let io = |e| WtError::io(&path, e);
    let mut tmp = tempfile::NamedTempFile::new_in(&parent.path).map_err(io)?;
    tmp.write_all(after_bytes).map_err(io)?;
    tmp.as_file()
        .set_permissions(permissions.clone())
        .and_then(|_| tmp.as_file().sync_all())
        .map_err(io)?;
    if check_current(&path, expected_before_bytes)? != permissions {
        return Err(invalid(
            "Revert cancelled: file permissions changed; refresh the diff",
        ));
    }
    tmp.persist(&path).map_err(|e| io(e.error))?;
    Ok(saved)
}

/// Restore the exact captured revision in its original worktree.
pub fn undo_reversible_revert(
    worktree_root: &Path,
    env: &WtEnv,
    receipt: &RevertReceipt,
) -> WtResult<()> {
    let rel = revert_path(&receipt.rel_path)?;
    if key(worktree_root) != receipt.worktree_key || !receipt.revision_id.starts_with("id:") {
        return Err(invalid("invalid revision or wrong worktree for undo"));
    }
    let (store, _) = revert_store(worktree_root, env)?;
    // restore_revision publishes a private temporary file. Retain the current mode.
    let parent = Directory::parent(worktree_root, rel)
        .ok_or_else(|| invalid("missing or symlinked undo directory"))?;
    let path = parent
        .path
        .join(rel.file_name().ok_or_else(|| invalid("missing filename"))?);
    let permissions = schema::regular(&path, OpenOptions::new().read(true))?
        .metadata()
        .map_err(|e| WtError::io(&path, e))?
        .permissions();
    store.restore_revision(
        worktree_root,
        &receipt.worktree_key,
        rel,
        &receipt.revision_id,
        &crate::ops_journal::next_op_id(),
    )?;
    schema::regular(&path, OpenOptions::new().read(true))?
        .set_permissions(permissions)
        .map_err(|e| WtError::io(&path, e))
}

fn eligible(rel: &Path) -> bool {
    store::path_text(rel).is_ok()
        && !is_secret_path(rel)
        && !rel.iter().any(|part| part.eq_ignore_ascii_case(".git"))
}

fn read_file(root: &Path, rel: &Path, limit: u64) -> Option<Vec<u8>> {
    let parent = Directory::parent(root, rel)?;
    let path = parent.path.join(rel.file_name()?);
    let meta = fs::symlink_metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > limit {
        return None;
    }
    let mut bytes = vec![];
    schema::regular(&path, OpenOptions::new().read(true))
        .ok()?
        .take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= limit).then_some(bytes)
}

// --ignored=matching can name an entire ignored directory instead of its files.
fn expand_ignored(root: &Path, rel: PathBuf, paths: &mut BTreeSet<PathBuf>) {
    let mut pending = vec![rel];
    while let Some(rel) = pending.pop() {
        if !eligible(&rel) {
            continue;
        }
        let Some(parent) = Directory::parent(root, &rel) else {
            continue;
        };
        let Some(name) = rel.file_name() else {
            continue;
        };
        let path = parent.path.join(name);
        if !fs::symlink_metadata(&path).is_ok_and(|m| m.is_dir()) {
            paths.insert(rel);
            continue;
        }
        if let Some(dir) = Directory::open(&path)
            && let Ok(entries) = fs::read_dir(&dir.path)
        {
            pending.extend(entries.flatten().map(|e| rel.join(e.file_name())));
        }
    }
}

fn dirty_paths(root: &Path, ignored: bool) -> Option<(bool, BTreeSet<PathBuf>)> {
    // Preserve NUL boundaries and never address a lossy substitute for a filename.
    let mut git = Command::new("git");
    for var in INHERITED_GIT_PATH_VARS {
        git.env_remove(var);
    }
    git.arg("-C")
        .arg(root)
        .args(["status", "--porcelain=v1", "-z", "--untracked-files=all"]);
    if ignored {
        git.arg("--ignored=matching");
    }
    let out = git.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let mut paths = BTreeSet::new();
    let mut records = out.stdout.split(|b| *b == 0);
    while let Some(record) = records.next().filter(|r| !r.is_empty()) {
        let status = record.get(..2)?;
        if status.contains(&b'R') || status.contains(&b'C') {
            records.next()?; // -z gives destination first, then the source
        }
        let Ok(name) = std::str::from_utf8(record.get(3..)?) else {
            continue;
        };
        if status == b"!!" && name.ends_with('/') {
            expand_ignored(root, name.trim_end_matches('/').into(), &mut paths);
        } else {
            paths.insert(name.into());
        }
    }
    Some((out.stdout.is_empty(), paths))
}

struct Snapshot<'a> {
    store: &'a LocalHistoryStore,
    root: &'a Path,
    op_id: Option<&'a str>,
    reason: HistoryReason,
    label: Option<&'a str>,
}
impl Snapshot<'_> {
    fn capture(&self, paths: &[PathBuf], source: Option<&Path>) -> WtResult<()> {
        let worktree_key = key(self.root);
        let (_guard, mut db) = self.store.db()?;
        let tx = db.transaction().wt()?;
        let mut batch = blobs::Batch::default();
        let limit = self.store.prefs.max_delete_binary_bytes;
        for rel in paths.iter().collect::<BTreeSet<_>>() {
            if !eligible(rel) {
                continue;
            }
            let Some(bytes) =
                read_file(self.root, rel, limit).or_else(|| read_file(source?, rel, limit))
            else {
                continue;
            };
            // Destructive replacements may need binary backups, but aren't deletions.
            self.store.insert(
                &tx,
                &mut batch,
                RecordRequest {
                    worktree_key: &worktree_key,
                    rel_path: rel,
                    bytes: &bytes,
                    reason: self.reason,
                    label: self.label,
                    op_id: self.op_id,
                    is_delete: false,
                },
            )?;
        }
        batch.finish(&self.store.blobs())?;
        tx.commit().wt()
    }
}

pub(crate) fn before_worktree_mutation(
    git_common_dir: &Path,
    worktree_root: &Path,
    env: &WtEnv,
    op_id: Option<&str>,
    reason: HistoryReason,
    label: Option<&str>,
) {
    let Some(store) = open_repo_store(git_common_dir, env) else {
        return;
    };
    let Some((clean, paths)) = dirty_paths(worktree_root, store.prefs.include_gitignored) else {
        return;
    };
    if clean {
        let _ = store.record_marker(&key(worktree_root), op_id, reason, label);
    } else {
        let _ = Snapshot {
            store: &store,
            root: worktree_root,
            op_id,
            reason,
            label,
        }
        .capture(&paths.into_iter().collect::<Vec<_>>(), None);
    }
}

pub(crate) fn before_paths_mutation(
    git_common_dir: &Path,
    worktree_root: &Path,
    env: &WtEnv,
    rel_paths: &[PathBuf],
    op_id: Option<&str>,
    reason: HistoryReason,
    label: Option<&str>,
) {
    if let Some(store) = open_repo_store(git_common_dir, env) {
        let snapshot = Snapshot {
            store: &store,
            root: worktree_root,
            op_id,
            reason,
            label,
        };
        if let Err(error) = snapshot.capture(rel_paths, None) {
            eprintln!("Local History backup failed: {error}");
        }
    }
}

pub(crate) fn rebind_worktree_path(
    git_common_dir: &Path,
    env: &WtEnv,
    old_root: &Path,
    new_root: &Path,
) {
    if let Some(store) = open_repo_store(git_common_dir, env) {
        let _ = store.rebind_worktree_lineage(&key(old_root), &key(new_root));
    }
}

pub(crate) fn swap_worktree_paths(
    git_common_dir: &Path,
    env: &WtEnv,
    root_a: &Path,
    root_b: &Path,
) {
    if let Some(store) = open_repo_store(git_common_dir, env) {
        let _ = store.swap_worktree_lineage(&key(root_a), &key(root_b));
    }
}

/// Snapshot transferred bytes under the child key; insert reuses the parent blob by digest.
pub(crate) fn copy_transferred_lineage(
    git_common_dir: &Path,
    env: &WtEnv,
    parent_root: &Path,
    child_root: &Path,
    rel_paths: &[PathBuf],
    op_id: Option<&str>,
) {
    if let Some(store) = open_repo_store(git_common_dir, env) {
        let _ = Snapshot {
            store: &store,
            root: child_root,
            op_id,
            reason: HistoryReason::Transferred,
            label: None,
        }
        .capture(rel_paths, Some(parent_root));
    }
}

pub(crate) fn record_external_label(
    git_common_dir: &Path,
    worktree_root: &Path,
    env: &WtEnv,
    op_id: Option<&str>,
    label: &str,
) {
    if let Some(store) = open_repo_store(git_common_dir, env) {
        let _ = store.record_marker(
            &key(worktree_root),
            op_id,
            HistoryReason::ExternalCommand,
            Some(label),
        );
    }
}

//! Best-effort snapshots at mutation boundaries. Never interpret a failed status as clean.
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
        let _ = Snapshot {
            store: &store,
            root: worktree_root,
            op_id,
            reason,
            label,
        }
        .capture(rel_paths, None);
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

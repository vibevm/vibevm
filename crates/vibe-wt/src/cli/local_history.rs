//! Local file history commands shared by both entry points.
#![deny(unsafe_code)]
use super::local_history_render as render;
use crate::{
    RepoContext, WtEnv, WtError, WtResult,
    display::DisplayPolicy,
    local_history::{LocalHistoryStore, unified_diff},
};
use serde_json::json;
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Debug, Clone, clap::Args)]
#[command(long_about = None, arg_required_else_help = true,
 after_help = "External edits are captured on open and before overwrite, not by a background filesystem watcher.")]
pub struct HistoryArgs {
    /// List this file's revisions, newest first.
    file: Option<PathBuf>,
    #[command(subcommand)]
    action: Option<Action>,
}

#[derive(Debug, Clone, clap::Subcommand)]
#[command(long_about = None)]
enum Action {
    /// List local revisions, newest first.
    #[command(long_about = None)]
    List { file: PathBuf },
    /// Read a snapshot by position (1 or #1).
    #[command(long_about = None)]
    Show {
        file: PathBuf,
        rev: String,
        /// Compare the snapshot to the working file.
        #[arg(long)]
        diff: bool,
        /// Write exact bytes, even for binary files.
        #[arg(long, conflicts_with = "diff")]
        raw: bool,
    },
    /// Back up the current file and restore a revision (1 or #1).
    #[command(long_about = None)]
    Restore { file: PathBuf, rev: String },
    /// Find deleted files, optionally under a directory.
    #[command(long_about = None)]
    Deleted { dir: Option<PathBuf> },
    /// Pin a worktree marker or the latest file revision.
    #[command(long_about = None)]
    Label {
        name: String,
        #[arg(long)]
        file: Option<PathBuf>,
        /// Unpin all labels with this name in the store.
        #[arg(long)]
        remove: bool,
    },
    /// Permanently erase this file's history and unreferenced contents.
    #[command(long_about = None)]
    Purge { file: PathBuf },
    /// Reclaim unpinned history according to age and size limits.
    #[command(long_about = None)]
    Gc,
    /// Inspect local storage, quotas and exclusions.
    #[command(long_about = None)]
    Status,
}

fn invalid(reason: &str) -> WtError {
    WtError::InvalidInput {
        field: "history".into(),
        reason: reason.into(),
    }
}
fn canonical(path: &Path) -> WtResult<PathBuf> {
    fs::canonicalize(path).map_err(|e| WtError::io(path, e))
}
fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

// Keep missing paths usable for deleted files. Never follow a symlink to
// select a different history or to compare an unrelated working file.
fn current(root: &Path, rel: &Path) -> WtResult<Option<Vec<u8>>> {
    let mut path = root.to_owned();
    for part in rel {
        path.push(part);
        match fs::symlink_metadata(&path) {
            Ok(m) if m.is_symlink() => return Err(invalid("symlink in diff path")),
            Ok(m) if path == root.join(rel) && !m.is_file() => {
                return Err(invalid("expected a regular file"));
            }
            Ok(_) => (),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(WtError::io(&path, e)),
        }
    }
    fs::read(&path).map(Some).map_err(|e| WtError::io(&path, e))
}

fn revision(store: &LocalHistoryStore, key: &str, path: &Path, rev: &str) -> WtResult<String> {
    if let Some(id) = rev.strip_prefix("id:")
        && id.parse::<i64>().is_ok_and(|n| n > 0)
    {
        return Ok(rev.into());
    }
    let index = rev
        .strip_prefix('#')
        .unwrap_or(rev)
        .parse::<usize>()
        .ok()
        .and_then(|i| i.checked_sub(1))
        .ok_or_else(|| invalid("expected 1-based position (1 or #1)"))?;
    // Freeze the position before another writer can shift it. Never fall back
    // to a same-numbered ID if an index is out of range.
    let view = store.list_file(key, path)?;
    let entry = view
        .entries
        .get(index)
        .ok_or_else(|| invalid("no such revision"))?;
    Ok(format!("id:{}", entry.id))
}

pub(super) fn run(
    cwd: &Path,
    env: &WtEnv,
    args: HistoryArgs,
    policy: DisplayPolicy,
) -> WtResult<()> {
    let action = match (args.action, args.file) {
        (Some(a), None) => a,
        (None, Some(file)) => Action::List { file },
        _ => return Err(invalid("expected a file or subcommand")),
    };
    let prefs = crate::config::load_user_prefs(env)?.history;
    let cwd = canonical(cwd)?;
    let (store, root, kind) = match RepoContext::discover(&cwd) {
        Ok(repo) => (
            LocalHistoryStore::open_git(&repo.git_common_dir, prefs.clone())?,
            canonical(
                repo.worktree_root
                    .as_deref()
                    .ok_or_else(|| invalid("history requires a working directory"))?,
            )?,
            "git",
        ),
        Err(_) if !cwd.ancestors().any(|p| p.join(".git").exists()) => {
            if env.history_nogit_dir().is_none() {
                return Err(invalid(
                    "non-Git history requires a user data directory (set XDG_DATA_HOME or HOME)",
                ));
            }
            (
                LocalHistoryStore::open_nogit(env, prefs.clone())?,
                cwd.clone(),
                "non-git",
            )
        }
        Err(e) => return Err(e),
    };
    let key = root
        .to_str()
        .ok_or_else(|| invalid("expected UTF-8 worktree path"))?;
    let relative = |path: PathBuf| -> WtResult<PathBuf> {
        let full = cwd.join(path);
        let rel = full
            .strip_prefix(&root)
            .map_err(|_| invalid("path outside history root"))?;
        if rel
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return Err(invalid("use a path without '..'"));
        }
        Ok(rel.components().collect())
    };
    let out = render::Output(policy);
    match action {
        Action::List { file } => {
            let path = relative(file)?;
            let view = store.list_file(key, &path)?;
            out.list(&path, &view)
        }
        Action::Show {
            file,
            rev,
            diff,
            raw,
        } => {
            let path = relative(file)?;
            let spec = revision(&store, key, &path, &rev)?;
            let (entry, bytes) = store.show_revision(key, &path, &spec)?;
            if diff {
                let disk = current(&root, &path)?;
                let old = if policy == DisplayPolicy::Json {
                    format!("{} ({spec})", path.display())
                } else if rev.starts_with("id:") {
                    format!("{} (snapshot)", path.display())
                } else {
                    format!("{} (#{})", path.display(), rev.trim_start_matches('#'))
                };
                let new = if disk.is_some() {
                    path.display().to_string()
                } else {
                    "/dev/null".into()
                };
                let d = unified_diff(&bytes, disk.as_deref().unwrap_or_default(), &old, &new);
                out.diff(&d)
            } else {
                out.content(&entry, &bytes, raw)
            }
        }
        Action::Restore { file, rev } => {
            let path = relative(file)?;
            let spec = revision(&store, key, &path, &rev)?;
            let op = format!("restore-{}-{}", now_ms(), std::process::id());
            let report = store.restore_revision(&root, key, &path, spec, &op)?;
            let backup = if report.saved_id.is_some() {
                "previous file backed up"
            } else {
                "no previous file"
            };
            out.emit(&report, &format!("Restored {} ({backup})", path.display()))
        }
        Action::Deleted { dir } => {
            let prefix = dir.map(relative).transpose()?;
            let mut rows = vec![];
            let mut seen = std::collections::HashSet::new();
            for entry in store.list_deleted(key, prefix.as_deref())? {
                let path = &entry.rel_path;
                if !seen.insert(path.clone())
                    || root
                        .join(path)
                        .try_exists()
                        .map_err(|e| WtError::io(path, e))?
                {
                    continue;
                }
                let count = store.list_file(key, path)?.entries.len();
                rows.push(render::Deleted {
                    entry,
                    revision_count: count,
                });
            }
            out.deleted(&rows)
        }
        Action::Label { name, file, remove } => {
            if name.trim().is_empty() {
                return Err(invalid("label cannot be empty"));
            }
            if remove {
                let n = store.remove_label(&name)?;
                out.emit(
                    &json!({"label":name,"removed":n}),
                    &format!("Removed {n} labels named {name}"),
                )
            } else {
                let path = file.map(relative).transpose()?;
                let id = store.add_label(key, &name, path.as_deref(), None)?;
                out.emit(&json!({"label":name,"id":id}), &format!("Pinned {name}"))
            }
        }
        Action::Purge { file } => out.reclaimed(&store.purge_path(key, &relative(file)?)?),
        Action::Gc => out.reclaimed(&store.run_gc(now_ms())?),
        Action::Status => out.status(kind, &store.status()?, &prefs),
    }
}

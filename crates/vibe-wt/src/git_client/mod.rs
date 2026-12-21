#![deny(unsafe_code)]
pub use crate::local_history::hooks::{
    RevertReceipt, revert_hunk_or_lines_reversible, undo_reversible_revert,
};
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

mod accept_bulk;
pub use accept_bulk::*;
mod accept_op;
pub use accept_op::*;
pub use file_changes::{FileChanges, HunkChangeStatus, HunkKey, file_changes};
pub mod blame;
pub mod blame_service;
mod change_tree;
pub mod changelists;
pub mod compare;
pub mod file_changes;
pub mod hunk_key;
pub(crate) mod live;
pub mod place_id;
pub mod reanchor;
pub use changelists::*;
pub use compare::*;
pub use reanchor::{ReanchorReport, reanchor_place};
mod conflicts;
mod remote_diag;
mod remote_ops;
mod remote_pull;
pub use remote_diag::*;
pub use remote_ops::*;
pub use remote_pull::*;
mod merge_3way;
pub use merge_3way::*;
mod diff_view;
mod patch_synth;
pub mod staging_op;
pub use staging_op::*;
mod rollback_op;
mod selection;
pub use patch_synth::*;
pub use rollback_op::*;
mod commit_op;
pub mod index_merge;
pub use index_merge::*;
mod commit_support;
pub(crate) mod undo_index;
use commit_support::*;
mod commit_diff;
pub(crate) mod history_ops;
pub use change_tree::*;
pub use commit_diff::*;
pub use commit_op::*;
pub use conflicts::*;
pub use diff_view::*;
pub use history_ops::*;
pub use selection::*;
mod log_stream;
pub(crate) mod tags;
pub use log_stream::*;
pub use tags::*;

use crate::{RepoContext, WtError, WtResult};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Content layer requested by a client.
/// ```
/// use vibe_wt::git_client::RevisionSource;
/// assert_eq!(RevisionSource::Head, RevisionSource::Head);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RevisionSource {
    /// Committed content.
    Head,
    /// Staged content.
    Index,
    /// Working content.
    Worktree,
    /// Saved shelf identifier.
    Shelf(String),
}

/// Read-only repository inventory.
/// ```
/// let _inspect = vibe_wt::git_client::inspect_repo_snapshot;
/// ```
#[derive(Debug, Clone)]
pub struct RepoSnapshot {
    /// Shared Git administration directory.
    pub common_dir: PathBuf,
    /// Canonical working directory.
    pub worktree_root: PathBuf,
    /// Symbolic branch, including unborn branches.
    pub branch: Option<String>,
    /// Current commit, absent on unborn branches.
    pub head_oid: Option<String>,
    /// Whether HEAD is detached.
    pub is_detached: bool,
    /// Git operation reported by the per-worktree admin directory.
    pub in_progress_op: Option<String>,
    /// Changed and outside-Git paths.
    pub changes: ChangeTree,
    /// Unmerged paths and operation state.
    pub conflicts: ConflictSet,
}

/// Inspect without creating audit logs or refreshing the index.
/// ```
/// let _inspect = vibe_wt::git_client::inspect_repo_snapshot;
/// ```
pub fn inspect_repo_snapshot(worktree_root: &Path) -> WtResult<RepoSnapshot> {
    crate::git::audit::without_preview_writes(|| {
        let repo = RepoContext::discover(worktree_root)?;
        let root = root(&repo)?;
        let head_oid = optional_git(&repo, &root, &["rev-parse", "--verify", "HEAD"])?;
        let branch = optional_git(
            &repo,
            &root,
            &["symbolic-ref", "--quiet", "--short", "HEAD"],
        )?;
        let admin = crate::ops_remove::gates::resolve_worktree_git_dir(&repo, &root)?;
        Ok(RepoSnapshot {
            common_dir: repo.git_common_dir.clone(),
            worktree_root: root.clone(),
            is_detached: branch.is_none(),
            branch,
            head_oid,
            in_progress_op: crate::ops_remove::gates::git_operation_in_progress(&admin)
                .map(str::to_owned),
            changes: ChangeTree::inspect(&repo, &root)?,
            conflicts: ConflictSet::inspect(&repo, &root)?,
        })
    })
}

fn invalid(reason: impl ToString) -> WtError {
    WtError::MergePrecondition {
        reason: reason.to_string(),
    }
}
fn root(repo: &RepoContext) -> WtResult<PathBuf> {
    repo.worktree_root
        .clone()
        .ok_or_else(|| invalid("a working tree is required"))
}
fn relative(path: &str) -> WtResult<&str> {
    if path.is_empty()
        || path.contains('\0')
        || path.contains('\\')
        || Path::new(path).is_absolute()
        || path
            .split('/')
            .any(|p| p.is_empty() || matches!(p, "." | "..") || p.eq_ignore_ascii_case(".git"))
    {
        return Err(invalid("expected a safe relative leaf path"));
    }
    Ok(path)
}
// Inspect every ancestor before accessing the leaf: symlink_metadata alone only
// protects the final component of a pathname.
fn safe_path(root: &Path, rel: &str) -> WtResult<PathBuf> {
    relative(rel)?;
    let mut path = root.to_path_buf();
    let parts: Vec<_> = rel.split('/').collect();
    for (i, part) in parts.iter().enumerate() {
        path.push(part);
        if i + 1 < parts.len() {
            match std::fs::symlink_metadata(&path) {
                Ok(m) if m.is_dir() && !m.is_symlink() => (),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                _ => return Err(invalid("path ancestor is not a real directory")),
            }
        }
    }
    Ok(path)
}
fn optional_git(repo: &RepoContext, root: &Path, args: &[&str]) -> WtResult<Option<String>> {
    let mut full = vec!["--no-optional-locks"];
    full.extend_from_slice(args);
    let out = repo.git(root, &full)?;
    Ok(out.success.then(|| out.stdout_trimmed()))
}
fn git(repo: &RepoContext, root: &Path, args: &[&str]) -> WtResult<Vec<u8>> {
    let mut full = vec!["--no-optional-locks", "--literal-pathspecs"];
    full.extend_from_slice(args);
    let out = repo.git(root, &full)?;
    if !out.success {
        return Err(WtError::Git {
            args: full.join(" "),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
            code: out.status_code,
        });
    }
    Ok(out.stdout)
}

/// Counts against a locally cached upstream, without fetching.
/// ```
/// let _: Option<vibe_wt::git_client::RemoteAheadBehind> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteAheadBehind {
    /// Full cached tracking ref.
    pub tracking_ref: String,
    /// Commits present only locally.
    pub ahead: usize,
    /// Commits present only upstream.
    pub behind: usize,
}
/// Inspect cached refs strictly offline, without audit or index writes.
/// ```
/// let _ = vibe_wt::git_client::inspect_remote_ahead_behind;
/// ```
pub fn inspect_remote_ahead_behind(
    repo: &RepoContext,
    worktree_root: &Path,
    branch: Option<&str>,
) -> WtResult<Option<RemoteAheadBehind>> {
    crate::git::audit::without_preview_writes(|| {
        let (branch, rev) = if let Some(b) = branch {
            if !crate::is_valid_literal_branch_name(b) {
                return Err(invalid("expected a literal local branch"));
            }
            (b.to_owned(), format!("refs/heads/{b}"))
        } else {
            let Some(b) = optional_git(
                repo,
                worktree_root,
                &["symbolic-ref", "--quiet", "--short", "HEAD"],
            )?
            else {
                return Ok(None);
            };
            (b, "HEAD".into())
        };
        if optional_git(
            repo,
            worktree_root,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("{rev}^{{commit}}"),
            ],
        )?
        .is_none()
        {
            return Ok(None);
        }
        let mut tracking = optional_git(
            repo,
            worktree_root,
            &[
                "rev-parse",
                "--symbolic-full-name",
                "--verify",
                "--quiet",
                &format!("{branch}@{{upstream}}"),
            ],
        )?;
        if tracking.is_none() {
            tracking = crate::family::FamilyStore::new(&repo.git_common_dir)
                .read()?
                .branches
                .get(&format!("refs/heads/{branch}"))
                .and_then(|b| b.remote_cache.as_ref())
                .and_then(|c| c.tracking_ref.clone());
        }
        let Some(tracking_ref) = tracking else {
            return Ok(None);
        };
        if optional_git(
            repo,
            worktree_root,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                "--end-of-options",
                &format!("{tracking_ref}^{{commit}}"),
            ],
        )?
        .is_none()
        {
            return Ok(None);
        }
        let raw = git(
            repo,
            worktree_root,
            &[
                "rev-list",
                "--left-right",
                "--count",
                &format!("{rev}...{tracking_ref}"),
                "--",
            ],
        )?;
        let text = std::str::from_utf8(&raw).map_err(invalid)?;
        let mut counts = text.split_whitespace();
        let ahead = counts
            .next()
            .ok_or_else(|| invalid("missing ahead count"))?
            .parse()
            .map_err(invalid)?;
        let behind = counts
            .next()
            .ok_or_else(|| invalid("missing behind count"))?
            .parse()
            .map_err(invalid)?;
        Ok(Some(RemoteAheadBehind {
            tracking_ref,
            ahead,
            behind,
        }))
    })
}

// Separate storage primitives keep the changelist model focused on transactions.
mod changelist_io {
    use super::{WtError, WtResult, invalid};
    use std::{
        fs::{self, File, OpenOptions},
        path::Path,
        time::{Duration, Instant},
    };
    pub(super) struct Lock(File, pub(super) Option<super::reanchor::CommitLayout>);
    impl Drop for Lock {
        fn drop(&mut self) {
            let _ = self.0.unlock();
        }
    }
    pub(super) fn check(p: &Path, dir: bool) -> WtResult<bool> {
        match fs::symlink_metadata(p) {
            Ok(m)
                if !vibe_reflink::is_symlink_or_junction(&m)
                    && if dir { m.is_dir() } else { m.is_file() } =>
            {
                Ok(true)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(WtError::io(p, e)),
            _ => Err(invalid("unsafe changelist storage path")),
        }
    }
    pub(super) fn options() -> OpenOptions {
        let mut o = OpenOptions::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            o.mode(0o600)
                .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            o.custom_flags(0x0020_0000);
        }
        o
    }
    pub(super) fn acquire(dir: &Path) -> WtResult<Lock> {
        if !check(&dir, true)? {
            match fs::create_dir(&dir) {
                Ok(()) => (),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    check(&dir, true)?;
                }
                Err(e) => return Err(WtError::io(&dir, e)),
            }
        }
        let p = dir.join("changelists.lock");
        check(&p, false)?;
        let f = options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&p)
            .map_err(|e| WtError::io(&p, e))?;
        let m = f.metadata().map_err(|e| WtError::io(&p, e))?;
        if !m.is_file() || vibe_reflink::is_symlink_or_junction(&m) {
            return Err(invalid("unsafe changelists lock"));
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut ms = 10;
        loop {
            match f.try_lock() {
                Ok(()) => return Ok(Lock(f, None)),
                Err(fs::TryLockError::Error(e)) => return Err(WtError::io(&p, e)),
                Err(fs::TryLockError::WouldBlock) => {
                    let left = deadline.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        return Err(invalid("changelists lock contention: timed out"));
                    }
                    std::thread::sleep(left.min(Duration::from_millis(ms)));
                    ms = (ms * 2).min(100);
                }
            }
        }
    }
}

/// Inspect the last commit and all cached remote/child reachability evidence.
/// ```
/// let _ = vibe_wt::git_client::inspect_last_commit_for_amend;
/// ```
pub fn inspect_last_commit_for_amend(
    repo: &RepoContext,
    worktree_root: &Path,
) -> WtResult<AmendPreview> {
    use crate::{family::FamilyStore, git::audit::without_preview_writes};
    use commit_op::{commit_error, text};
    without_preview_writes(|| {
        let p = worktree_root;
        let head_oid = text(git(repo, p, &["rev-parse", "HEAD^{commit}"])?)?;
        let branch = optional_git(repo, p, &["symbolic-ref", "-q", "HEAD"])?;
        let message = String::from_utf8(git(repo, p, &["show", "-s", "--format=%B", "HEAD"])?)
            .map_err(commit_error)?;
        let changed_paths = git(
            repo,
            p,
            &[
                "diff-tree",
                "--no-commit-id",
                "--name-only",
                "-r",
                "-z",
                "--root",
                "-m",
                "--first-parent",
                "HEAD",
            ],
        )?
        .split(|b| *b == 0)
        .filter(|s| !s.is_empty())
        .map(|s| String::from_utf8(s.to_vec()).map_err(commit_error))
        .collect::<WtResult<_>>()?;
        let pushed_to_refs = text(git(
            repo,
            p,
            &[
                "for-each-ref",
                "--contains",
                "HEAD",
                "--format=%(refname)",
                "refs/remotes",
            ],
        )?)?
        .lines()
        .map(str::to_owned)
        .collect();
        let affected_children = FamilyStore::new(&repo.git_common_dir)
            .read()?
            .branches
            .values()
            .filter(|b| {
                (branch.is_some() && b.logical_parent == branch)
                    || b.fork_frontier.contains(&head_oid)
            })
            .map(|b| b.full_ref.clone())
            .collect();
        Ok(AmendPreview {
            head_oid,
            message,
            changed_paths,
            pushed_to_refs,
            affected_children,
        })
    })
}

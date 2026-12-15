specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

mod change_tree;
mod conflicts;
mod diff_view;
mod selection;
pub use change_tree::*;
pub use conflicts::*;
pub use diff_view::*;
pub use selection::*;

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

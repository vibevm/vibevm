specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

use super::{git, invalid, root, safe_path};
use crate::{RepoContext, WtError, WtResult};
use std::{
    fs,
    io::{BufRead, BufReader},
    path::Path,
};

/// Supported Git state-machine operation.
/// ```
/// let _ = vibe_wt::git_client::ConflictOpKind::Merge;
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictOpKind {
    /// Merge in progress.
    Merge,
    /// Rebase in progress.
    Rebase,
    /// Cherry-pick in progress.
    CherryPick,
    /// Revert in progress.
    Revert,
}
impl ConflictOpKind {
    fn command(self) -> &'static str {
        match self {
            Self::Merge => "merge",
            Self::Rebase => "rebase",
            Self::CherryPick => "cherry-pick",
            Self::Revert => "revert",
        }
    }
}
/// Unmerged path and its remaining marker positions.
/// ```
/// let _: Option<vibe_wt::git_client::ConflictEntry> = None;
/// ```
#[derive(Debug, Clone)]
pub struct ConflictEntry {
    /// Validated relative path.
    pub rel_path: String,
    /// At least one marker remains.
    pub has_markers: bool,
    /// One-based marker line numbers.
    pub marker_lines: Vec<usize>,
}
/// Unmerged inventory, preserving unsupported operation names.
/// ```
/// assert!(vibe_wt::git_client::ConflictSet::default().entries.is_empty());
/// ```
#[derive(Debug, Clone, Default)]
pub struct ConflictSet {
    /// Recognized operation.
    pub in_progress: Option<ConflictOpKind>,
    /// Unsupported operation such as bisect.
    pub other_in_progress_op: Option<String>,
    /// Unique sorted unmerged paths.
    pub entries: Vec<ConflictEntry>,
}
impl ConflictSet {
    /// Inspect conflict state in this worktree's admin directory.
    /// ```
    /// let _ = vibe_wt::git_client::ConflictSet::inspect;
    /// ```
    pub fn inspect(repo: &RepoContext, worktree_root: &Path) -> WtResult<Self> {
        crate::git::audit::without_preview_writes(|| {
            let admin = crate::ops_remove::gates::resolve_worktree_git_dir(repo, worktree_root)?;
            let op = crate::ops_remove::gates::git_operation_in_progress(&admin);
            let in_progress = match op {
                Some("merge") => Some(ConflictOpKind::Merge),
                Some("rebase") => Some(ConflictOpKind::Rebase),
                Some("cherry-pick") => Some(ConflictOpKind::CherryPick),
                Some("revert") => Some(ConflictOpKind::Revert),
                _ => None,
            };
            let mut out = Self {
                in_progress,
                other_in_progress_op: op.filter(|_| in_progress.is_none()).map(str::to_owned),
                entries: vec![],
            };
            let raw = git(
                repo,
                worktree_root,
                &["diff-files", "--name-only", "--diff-filter=U", "-z"],
            )?;
            let mut paths = std::collections::BTreeSet::new();
            for path in raw.split(|b| *b == 0).filter(|s| !s.is_empty()) {
                paths.insert(std::str::from_utf8(path).map_err(invalid)?);
            }
            for rel in paths {
                let marker_lines = check_markers_cleared(worktree_root, rel)?;
                out.entries.push(ConflictEntry {
                    rel_path: rel.into(),
                    has_markers: !marker_lines.is_empty(),
                    marker_lines,
                });
            }
            Ok(out)
        })
    }
}
/// Scan only regular files, never symbolic links, for standard conflict markers.
/// ```
/// let _ = vibe_wt::git_client::check_markers_cleared;
/// ```
pub fn check_markers_cleared(worktree_root: &Path, rel_path: &str) -> WtResult<Vec<usize>> {
    let p = safe_path(worktree_root, rel_path)?;
    let m = fs::symlink_metadata(&p).map_err(|e| WtError::io(&p, e))?;
    if !m.is_file() {
        return Err(invalid("marker inspection requires a regular file"));
    }
    let file = crate::ops_trash::open_regular_nofollow(&p, false, None)?;
    let mut result = vec![];
    for (i, line) in BufReader::new(file).split(b'\n').enumerate() {
        let line = line.map_err(|e| WtError::io(&p, e))?;
        if [b"<<<<<<<", b"=======", b">>>>>>>"]
            .iter()
            .any(|marker| line.starts_with(*marker))
        {
            result.push(i + 1);
        }
    }
    Ok(result)
}
/// Stage resolved unmerged leaves and continue the recognized operation.
/// ```
/// let _ = vibe_wt::git_client::continue_in_progress_op;
/// ```
pub fn continue_in_progress_op(worktree_root: &Path) -> WtResult<ConflictOpKind> {
    finish(worktree_root, true)
}
/// Abort the recognized operation; unsupported operations are rejected.
/// ```
/// let _ = vibe_wt::git_client::abort_in_progress_op;
/// ```
pub fn abort_in_progress_op(worktree_root: &Path) -> WtResult<ConflictOpKind> {
    finish(worktree_root, false)
}
fn finish(worktree_root: &Path, continuing: bool) -> WtResult<ConflictOpKind> {
    let repo = RepoContext::discover(worktree_root)?;
    let root = root(&repo)?;
    let set = ConflictSet::inspect(&repo, &root)?;
    let op = set.in_progress.ok_or_else(|| {
        invalid(format!(
            "unsupported or absent operation: {:?}",
            set.other_in_progress_op
        ))
    })?;
    if continuing {
        if set.entries.iter().any(|e| e.has_markers) {
            return Err(invalid("conflict markers remain"));
        }
        if !set.entries.is_empty() {
            let mut args = vec!["add", "--"];
            args.extend(set.entries.iter().map(|e| e.rel_path.as_str()));
            git(&repo, &root, &args)?;
        }
    }
    let out = crate::git::run_git(
        &root,
        &[
            "-c",
            "core.editor=true",
            op.command(),
            if continuing { "--continue" } else { "--abort" },
        ],
        &[("GIT_EDITOR", std::ffi::OsStr::new("true"))],
        Some(&repo.audit),
    )?;
    if !out.success {
        return Err(WtError::Git {
            args: format!(
                "{} {}",
                op.command(),
                if continuing { "--continue" } else { "--abort" }
            ),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
            code: out.status_code,
        });
    }
    Ok(op)
}

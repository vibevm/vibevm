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
                let path = safe_path(worktree_root, rel)?;
                let marker_lines = match fs::symlink_metadata(&path) {
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => vec![],
                    Err(e) => return Err(WtError::io(&path, e)),
                    Ok(m) if m.is_file() => check_markers_cleared(worktree_root, rel)?,
                    Ok(m) if m.file_type().is_symlink() || m.is_dir() => vec![],
                    Ok(_) => return Err(invalid("marker inspection requires a regular file")),
                };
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
        if [b"<<<<<<<", b"|||||||", b"=======", b">>>>>>>"]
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
    finish(worktree_root, true, true)
}
/// Abort the recognized operation; unsupported operations are rejected.
/// ```
/// let _ = vibe_wt::git_client::abort_in_progress_op;
/// ```
pub fn abort_in_progress_op(worktree_root: &Path) -> WtResult<ConflictOpKind> {
    finish(worktree_root, false, true)
}
pub(crate) fn continue_in_progress_op_with_held_lease(
    worktree_root: &Path,
) -> WtResult<ConflictOpKind> {
    finish(worktree_root, true, false)
}
pub(crate) fn abort_in_progress_op_with_held_lease(
    worktree_root: &Path,
) -> WtResult<ConflictOpKind> {
    finish(worktree_root, false, false)
}
fn finish(worktree_root: &Path, continuing: bool, acquire_lease: bool) -> WtResult<ConflictOpKind> {
    let repo = RepoContext::discover(worktree_root)?;
    let root = root(&repo)?;
    let _lease = if acquire_lease {
        Some(crate::lease::acquire_mutation_lease_guard(
            &repo.git_common_dir,
            &root,
            "retry conflict operation",
        )?)
    } else {
        None
    };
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
            for entry in &set.entries {
                let p = safe_path(&root, &entry.rel_path)?;
                let is_regular = fs::symlink_metadata(&p).ok().is_some_and(|m| m.is_file());
                if !is_regular {
                    return Err(invalid(format!(
                        "unresolved non-regular or deleted conflict requires explicit resolution: {}",
                        entry.rel_path
                    )));
                }
            }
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

use super::merge_3way::{ChunkKind, ThreeWayChunk, bad};
struct Edit {
    start: usize,
    end: usize,
    replacement: Vec<String>,
    side: usize,
}
// LCS anchors retain insertions/deletions and repeated lines, rather than pairing
// unrelated lines by ordinal. Bound the matrix to reject excessive inputs safely.
fn edits(base: &[String], side: &[String], which: usize) -> WtResult<Vec<Edit>> {
    let width = side.len() + 1;
    let cells = (base.len() + 1)
        .checked_mul(width)
        .filter(|n| *n <= 8_000_000)
        .ok_or_else(|| bad("text alignment too large; choose a whole side"))?;
    let mut lcs = vec![0u32; cells];
    for i in (0..base.len()).rev() {
        for j in (0..side.len()).rev() {
            lcs[i * width + j] = if base[i] == side[j] {
                lcs[(i + 1) * width + j + 1] + 1
            } else {
                lcs[(i + 1) * width + j].max(lcs[i * width + j + 1])
            };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, vec![]);
    while i < base.len() || j < side.len() {
        if i < base.len() && j < side.len() && base[i] == side[j] {
            i += 1;
            j += 1;
            continue;
        }
        let (start, from) = (i, j);
        while i < base.len() || j < side.len() {
            if i < base.len() && j < side.len() && base[i] == side[j] {
                break;
            }
            if j < side.len()
                && (i == base.len() || lcs[i * width + j + 1] > lcs[(i + 1) * width + j])
            {
                j += 1;
            } else {
                i += 1;
            }
        }
        out.push(Edit {
            start,
            end: i,
            replacement: side[from..j].to_vec(),
            side: which,
        });
    }
    Ok(out)
}
fn chunk(out: &mut Vec<ThreeWayChunk>, base: Vec<String>, ours: Vec<String>, theirs: Vec<String>) {
    let kind = if base == ours && base == theirs {
        ChunkKind::Common
    } else if ours == theirs {
        ChunkKind::BothSame
    } else if base == theirs {
        ChunkKind::OursOnly
    } else if base == ours {
        ChunkKind::TheirsOnly
    } else {
        ChunkKind::Conflict
    };
    let resolved = kind == ChunkKind::Common;
    out.push(ThreeWayChunk {
        id: out.len(),
        kind,
        result: base.clone(),
        base,
        ours,
        theirs,
        resolved,
    });
}
pub(super) fn align(
    base: &[String],
    ours: &[String],
    theirs: &[String],
) -> WtResult<Vec<ThreeWayChunk>> {
    let mut changes = edits(base, ours, 0)?;
    changes.extend(edits(base, theirs, 1)?);
    changes.sort_by_key(|e| (e.start, e.end));
    let (mut cursor, mut i, mut out) = (0, 0, vec![]);
    while i < changes.len() {
        let start = changes[i].start;
        if cursor < start {
            let common = base[cursor..start].to_vec();
            chunk(&mut out, common.clone(), common.clone(), common);
        }
        let (mut end, from) = (changes[i].end, i);
        i += 1;
        while i < changes.len() && (changes[i].start < end || changes[i].start == start) {
            end = end.max(changes[i].end);
            i += 1;
        }
        let mut sides = [vec![], vec![]];
        for (side, result) in sides.iter_mut().enumerate() {
            let mut pos = start;
            for e in changes[from..i].iter().filter(|e| e.side == side) {
                result.extend_from_slice(&base[pos..e.start]);
                result.extend(e.replacement.clone());
                pos = e.end;
            }
            result.extend_from_slice(&base[pos..end]);
        }
        let [ours, theirs] = sides;
        chunk(&mut out, base[start..end].to_vec(), ours, theirs);
        cursor = end;
    }
    if cursor < base.len() {
        let common = base[cursor..].to_vec();
        chunk(&mut out, common.clone(), common.clone(), common);
    }
    Ok(out)
}

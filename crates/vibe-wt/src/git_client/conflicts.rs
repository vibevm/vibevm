#![deny(unsafe_code)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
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
    /// Current branch, including the original branch during a rebase.
    pub current_branch: Option<String>,
    /// Merge source, rebase target, or commit being applied.
    pub incoming_label: Option<String>,
    /// Recognized operation.
    pub in_progress: Option<ConflictOpKind>,
    /// Unsupported operation such as bisect.
    pub other_in_progress_op: Option<String>,
    /// Unique sorted unmerged paths.
    pub entries: Vec<ConflictEntry>,
}
fn labels(admin: &Path, op: Option<ConflictOpKind>) -> (Option<String>, Option<String>) {
    use std::io::Read;
    let read = |name: &str| -> Option<String> {
        let file = crate::ops_trash::open_regular_nofollow(&admin.join(name), false, None).ok()?;
        let mut line = String::new();
        BufReader::new(file.take(4096)).read_line(&mut line).ok()?;
        (line.len() < 4096 && !line.trim().is_empty()).then(|| line.trim().to_owned())
    };
    let oid = |name: &str| {
        read(name)
            .filter(|s| matches!(s.len(), 40 | 64) && s.bytes().all(|b| b.is_ascii_hexdigit()))
            .map(|s| s[..7].to_owned())
    };
    let branch = read("HEAD").and_then(|s| s.strip_prefix("ref: refs/heads/").map(str::to_owned));
    let incoming = match op {
        Some(ConflictOpKind::Rebase) => {
            for dir in ["rebase-merge", "rebase-apply"] {
                if admin.join(dir).symlink_metadata().is_ok_and(|m| m.is_dir()) {
                    let original = read(&format!("{dir}/head-name"))
                        .and_then(|s| s.strip_prefix("refs/heads/").map(str::to_owned));
                    return (original.or(branch), oid(&format!("{dir}/onto")));
                }
            }
            None
        }
        Some(ConflictOpKind::Merge) => read("MERGE_MSG")
            .and_then(|line| {
                [
                    "Merge branch '",
                    "Merge remote-tracking branch '",
                    "Merge tag '",
                ]
                .iter()
                .find_map(|prefix| {
                    let (name, rest) = line.strip_prefix(prefix)?.rsplit_once('\'')?;
                    (!name.is_empty()
                        && !name.contains(' ')
                        && (rest.is_empty() || rest.starts_with(" into ")))
                    .then(|| name.to_owned())
                })
            })
            .or_else(|| oid("MERGE_HEAD")),
        Some(ConflictOpKind::CherryPick) => oid("CHERRY_PICK_HEAD"),
        Some(ConflictOpKind::Revert) => oid("REVERT_HEAD"),
        None => None,
    };
    (branch, incoming)
}
impl ConflictSet {
    /// Inspect conflict state in this worktree's admin directory.
    /// ```
    /// let _ = vibe_wt::git_client::ConflictSet::inspect;
    /// ```
    pub fn inspect(repo: &RepoContext, worktree_root: &Path) -> WtResult<Self> {
        crate::git::audit::without_preview_writes(|| {
            let admin = crate::ops_remove::gates::resolve_worktree_git_dir(repo, worktree_root)?;
            // Git can leave REBASE_HEAD after a successful --continue. Only a
            // sequencer directory represents a rebase that can still continue.
            let op = match crate::ops_remove::gates::git_operation_in_progress(&admin) {
                Some("rebase")
                    if !admin.join("rebase-merge").is_dir()
                        && !admin.join("rebase-apply").is_dir() =>
                {
                    [
                        ("CHERRY_PICK_HEAD", "cherry-pick"),
                        ("REVERT_HEAD", "revert"),
                        ("BISECT_LOG", "bisect"),
                    ]
                    .into_iter()
                    .find_map(|(file, kind)| admin.join(file).exists().then_some(kind))
                }
                other => other,
            };
            let in_progress = match op {
                Some("merge") => Some(ConflictOpKind::Merge),
                Some("rebase") => Some(ConflictOpKind::Rebase),
                Some("cherry-pick") => Some(ConflictOpKind::CherryPick),
                Some("revert") => Some(ConflictOpKind::Revert),
                _ => None,
            };
            let (current_branch, incoming_label) = labels(&admin, in_progress);
            let mut out = Self {
                current_branch,
                incoming_label,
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
    continue_in_progress_op_outcome(worktree_root).map(|o| o.operation)
}
/// State observed under the lease after continuing an operation.
/// ```
/// let _: Option<vibe_wt::git_client::ConflictContinueOutcome> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ConflictContinueOutcome {
    pub operation: ConflictOpKind,
    pub completed: bool,
    pub head_oid: Option<String>,
    pub branch: Option<String>,
    pub remaining_conflicts: usize,
}
/// Continue, distinguishing a later conflicting rebase step from a Git error.
/// ```
/// let _ = vibe_wt::git_client::continue_in_progress_op_outcome;
/// ```
pub fn continue_in_progress_op_outcome(worktree_root: &Path) -> WtResult<ConflictContinueOutcome> {
    run_operation(
        worktree_root,
        true,
        true,
        |repo, root, operation, result| {
            let after = match result {
                Ok(()) => ConflictSet::inspect(repo, root)?,
                Err(e)
                    if matches!(
                        operation,
                        ConflictOpKind::Rebase
                            | ConflictOpKind::CherryPick
                            | ConflictOpKind::Revert
                    ) =>
                {
                    match ConflictSet::inspect(repo, root) {
                        Ok(set)
                            if set.in_progress == Some(operation) && !set.entries.is_empty() =>
                        {
                            set
                        }
                        _ => return Err(e),
                    }
                }
                Err(e) => return Err(e),
            };
            let head = repo.git(root, &["rev-parse", "--short=7", "HEAD"])?;
            let branch = repo.git(root, &["symbolic-ref", "--short", "-q", "HEAD"])?;
            Ok(ConflictContinueOutcome {
                operation,
                completed: after.in_progress.is_none() && after.entries.is_empty(),
                head_oid: head.success.then(|| head.stdout_trimmed()),
                branch: branch.success.then(|| branch.stdout_trimmed()),
                remaining_conflicts: after.entries.len(),
            })
        },
    )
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
    run_operation(
        worktree_root,
        continuing,
        acquire_lease,
        |_, _, op, result| result.map(|()| op),
    )
}
fn run_operation<T>(
    worktree_root: &Path,
    continuing: bool,
    acquire_lease: bool,
    report: impl FnOnce(&RepoContext, &Path, ConflictOpKind, WtResult<()>) -> WtResult<T>,
) -> WtResult<T> {
    let repo = RepoContext::discover(worktree_root)?;
    let root = root(&repo)?;
    use super::history_ops::{PendingHistoryOp, session_lock};
    let _lock = acquire_lease
        .then(|| session_lock(&repo.git_common_dir))
        .transpose()?;
    let _lease = if acquire_lease {
        Some(crate::lease::acquire_mutation_lease_guard(
            &repo.git_common_dir,
            &root,
            "retry conflict operation",
        )?)
    } else {
        None
    };
    let pending = if acquire_lease {
        PendingHistoryOp::load(&repo, &root)?
    } else {
        None
    };
    let set = ConflictSet::inspect(&repo, &root)?;
    let pull = super::remote_pull::PendingPullOp::load(&repo, &root, &set, acquire_lease)?;
    if let Some(m) = &pull
        && set.in_progress.is_none()
    {
        m.recover(&repo, &root, continuing)?;
        return report(&repo, &root, m.kind, Ok(()));
    }
    if !continuing && let Some(m) = &pull {
        m.check_abort(&repo, &root)?;
    }
    if let Some(m) = &pending
        && set.in_progress != Some(m.kind)
    {
        if continuing
            && set.in_progress.is_none()
            && set.other_in_progress_op.is_none()
            && set.entries.is_empty()
        {
            let kind = m.kind;
            if let Some(m) = pending {
                m.finish(&repo, &root, true)?;
            }
            return report(&repo, &root, kind, Ok(()));
        }
        return Err(invalid(
            "pending history operation does not match Git state",
        ));
    }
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
    crate::local_history::hooks::before_worktree_mutation(
        &repo.git_common_dir,
        &root,
        &crate::WtEnv::empty(),
        None,
        crate::local_history::HistoryReason::BeforeConflictResolve,
        Some(if continuing {
            "conflict continue"
        } else {
            "conflict abort"
        }),
    );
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
    let result = if out.success {
        Ok(())
    } else {
        Err(WtError::Git {
            args: format!(
                "{} {}",
                op.command(),
                if continuing { "--continue" } else { "--abort" }
            ),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
            code: out.status_code,
        })
    };
    if let Some(mut m) = pull {
        let after = ConflictSet::inspect(&repo, &root)?;
        m.transition(&repo, &root, &after, continuing, result.is_ok())?;
    }
    if let Some(m) = pending {
        let after = ConflictSet::inspect(&repo, &root)?;
        if result.is_ok() && after.in_progress.is_none() && after.entries.is_empty() {
            m.finish(&repo, &root, continuing)?;
        } else if result.is_err() && continuing && after.entries.is_empty() {
            let _ = git(&repo, &root, &[op.command(), "--abort"]);
            m.finish(&repo, &root, false)?;
        }
    }
    report(&repo, &root, op, result)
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

#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::{HunkSelection, git, relative, safe_path};
use crate::{RepoContext, WtError, WtResult};
use std::{fs, io::Read, path::Path};

/// A byte-preserving diff line role.
/// ```
/// let _ = vibe_wt::git_client::RawLineKind::Added;
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RawLineKind {
    Context,
    Added,
    Removed,
}
/// Coordinates are one-based; bytes include the original line ending.
/// ```
/// let _: Option<vibe_wt::git_client::RawDiffLine> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawDiffLine {
    pub kind: RawLineKind,
    pub old_line: Option<usize>,
    pub new_line: Option<usize>,
    pub raw_bytes: Vec<u8>,
}
/// Unified-diff coordinates: an empty range starts after the named line.
/// ```
/// let _: Option<vibe_wt::git_client::RawHunk> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawHunk {
    pub hunk_index: usize,
    pub old_start: usize,
    pub old_count: usize,
    pub new_start: usize,
    pub new_count: usize,
    pub lines: Vec<RawDiffLine>,
}
fn bad(reason: impl ToString) -> WtError {
    WtError::InvalidInput {
        field: "hunk".into(),
        reason: reason.to_string(),
    }
}
fn lines(bytes: &[u8]) -> Vec<&[u8]> {
    bytes.split_inclusive(|b| *b == b'\n').collect()
}
fn offset(start: usize, count: usize) -> WtResult<usize> {
    if count == 0 {
        Ok(start)
    } else {
        start
            .checked_sub(1)
            .ok_or_else(|| bad("zero line coordinate"))
    }
}
fn range(s: &str) -> WtResult<(usize, usize)> {
    let (start, count) = s
        .get(1..)
        .ok_or_else(|| bad("missing range"))?
        .split_once(',')
        .unwrap_or((&s[1..], "1"));
    Ok((start.parse().map_err(bad)?, count.parse().map_err(bad)?))
}
/// Inspect full raw blobs without index refresh, filters, hooks or repository writes.
/// ```
/// let _ = vibe_wt::git_client::inspect_raw_hunks;
/// ```
pub fn inspect_raw_hunks(
    repo: &RepoContext,
    worktree_root: &Path,
    base_rev: Option<&str>,
    old_path: Option<&str>,
    rel_path: &str,
) -> WtResult<(Vec<u8>, Vec<u8>, Vec<RawHunk>)> {
    inspect_raw_hunks_bounded(
        repo,
        worktree_root,
        base_rev,
        old_path,
        rel_path,
        RAW_HUNK_HARD_BYTES,
    )
}
/// Initial preview budget per side. Explicit expansion still obeys the hard cap.
pub const RAW_HUNK_SOFT_BYTES: usize = 512 * 1024;
pub const RAW_HUNK_HARD_BYTES: usize = 8 * 1024 * 1024;

/// Bound both sides before reading, even if a ref moves or the file grows.
pub fn inspect_raw_hunks_bounded(
    repo: &RepoContext,
    worktree_root: &Path,
    base_rev: Option<&str>,
    old_path: Option<&str>,
    rel_path: &str,
    max_bytes: usize,
) -> WtResult<(Vec<u8>, Vec<u8>, Vec<RawHunk>)> {
    let limit = max_bytes.min(RAW_HUNK_HARD_BYTES);
    let oversized = || bad(format!("raw diff exceeds {limit} byte limit"));
    crate::git::audit::without_preview_writes(|| {
        let old_path = relative(old_path.unwrap_or(rel_path))?;
        let base = if let Some(rev) = base_rev {
            let listing = git(repo, worktree_root, &["ls-tree", "-z", rev, "--", old_path])?;
            if listing.is_empty() {
                vec![]
            } else {
                let row = listing
                    .split(|b| *b == 9)
                    .next()
                    .ok_or_else(|| bad("missing tree entry"))?;
                let mut fields = std::str::from_utf8(row).map_err(bad)?.split_whitespace();
                if fields.nth(1) != Some("blob") {
                    return Err(bad("expected a blob"));
                }
                let oid = fields.next().ok_or_else(|| bad("missing blob id"))?;
                let size = git(repo, worktree_root, &["cat-file", "-s", oid])?;
                if std::str::from_utf8(&size)
                    .map_err(bad)?
                    .trim()
                    .parse::<u64>()
                    .map_err(bad)?
                    > limit as u64
                {
                    return Err(oversized());
                }
                git(repo, worktree_root, &["cat-file", "blob", oid])?
            }
        } else {
            vec![]
        };
        let path = safe_path(worktree_root, rel_path)?;
        let work = match fs::symlink_metadata(&path) {
            Ok(m) if !m.is_file() || m.is_symlink() => {
                return Err(bad("raw hunks require a regular file"));
            }
            Ok(m) => {
                if m.len() > limit as u64 {
                    return Err(oversized());
                }
                let mut bytes = Vec::new();
                crate::ops_trash::open_regular_nofollow(&path, false, None)?
                    .take(limit as u64 + 1)
                    .read_to_end(&mut bytes)
                    .map_err(|e| WtError::io(&path, e))?;
                if bytes.len() > limit {
                    return Err(oversized());
                }
                bytes
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => vec![],
            Err(e) => return Err(WtError::io(&path, e)),
        };
        let hunks = canonical_hunks(repo, worktree_root, &base, &work)?;
        Ok((base, work, hunks))
    })
}
/// Compute the same zero-context hunks used by stage and unstage for two blob contents.
/// ```
/// let _ = vibe_wt::git_client::canonical_hunks;
/// ```
pub fn canonical_hunks(
    repo: &RepoContext,
    worktree_root: &Path,
    base: &[u8],
    work: &[u8],
) -> WtResult<Vec<RawHunk>> {
    let temp = tempfile::tempdir().map_err(|e| WtError::io(worktree_root, e))?;
    let a = temp.path().join("base");
    let b = temp.path().join("work");
    fs::write(&a, &base).map_err(|e| WtError::io(&a, e))?;
    fs::write(&b, &work).map_err(|e| WtError::io(&b, e))?;
    let out = repo.git(
        worktree_root,
        &[
            "--no-optional-locks",
            "diff",
            "--no-index",
            "--text",
            "--no-ext-diff",
            "--no-textconv",
            "--unified=0",
            "--inter-hunk-context=0",
            "--no-color",
            "--",
            a.to_str().ok_or_else(|| bad("non-UTF8 temporary path"))?,
            b.to_str().ok_or_else(|| bad("non-UTF8 temporary path"))?,
        ],
    )?;
    if !matches!(out.status_code, Some(0 | 1)) {
        return Err(bad(String::from_utf8_lossy(&out.stderr)));
    }
    let (old, new) = (lines(&base), lines(&work));
    let mut hunks = vec![];
    for header in out
        .stdout
        .split(|b| *b == b'\n')
        .filter(|l| l.starts_with(b"@@ "))
    {
        let header = String::from_utf8_lossy(header);
        let mut fields = header.split_whitespace().skip(1);
        let (os, oc) = range(fields.next().ok_or_else(|| bad("missing old range"))?)?;
        let (ns, nc) = range(fields.next().ok_or_else(|| bad("missing new range"))?)?;
        let mut raw = vec![];
        for (kind, source, start, count) in [
            (RawLineKind::Removed, &old, os, oc),
            (RawLineKind::Added, &new, ns, nc),
        ] {
            let begin = offset(start, count)?;
            let slice = source
                .get(begin..begin + count)
                .ok_or_else(|| bad("diff range outside blob"))?;
            for (i, bytes) in slice.iter().enumerate() {
                raw.push(RawDiffLine {
                    kind,
                    old_line: (kind == RawLineKind::Removed).then_some(begin + i + 1),
                    new_line: (kind == RawLineKind::Added).then_some(begin + i + 1),
                    raw_bytes: bytes.to_vec(),
                });
            }
        }
        hunks.push(RawHunk {
            hunk_index: hunks.len(),
            old_start: os,
            old_count: oc,
            new_start: ns,
            new_count: nc,
            lines: raw,
        });
    }
    Ok(hunks)
}
/// Apply only selected changes; inclusive ranges index the raw hunk's lines.
/// ```
/// assert_eq!(vibe_wt::git_client::synthesize_partial_bytes(b"a\r\n", b"a\r\n", &[], &[]).unwrap(), b"a\r\n");
/// ```
pub fn synthesize_partial_bytes(
    base_bytes: &[u8],
    worktree_bytes: &[u8],
    hunks: &[RawHunk],
    selections: &[HunkSelection],
) -> WtResult<Vec<u8>> {
    synthesize(base_bytes, worktree_bytes, hunks, selections, false)
}
/// Revert selected changes and retain every unselected working byte.
/// ```
/// assert_eq!(vibe_wt::git_client::synthesize_reverted_bytes(b"a", b"a", &[], &[]).unwrap(), b"a");
/// ```
pub fn synthesize_reverted_bytes(
    base_bytes: &[u8],
    worktree_bytes: &[u8],
    hunks: &[RawHunk],
    selections: &[HunkSelection],
) -> WtResult<Vec<u8>> {
    synthesize(base_bytes, worktree_bytes, hunks, selections, true)
}
/// Revert one hunk or its selected inclusive line ranges.
pub fn synthesize_partial_revert_bytes(
    old_bytes: &[u8],
    new_bytes: &[u8],
    hunks: &[RawHunk],
    selection: &HunkSelection,
) -> WtResult<Vec<u8>> {
    synthesize_reverted_bytes(old_bytes, new_bytes, hunks, std::slice::from_ref(selection))
}
fn synthesize(
    base: &[u8],
    work: &[u8],
    hunks: &[RawHunk],
    selections: &[HunkSelection],
    revert: bool,
) -> WtResult<Vec<u8>> {
    use std::collections::HashMap;
    let by_id: HashMap<_, _> = hunks.iter().map(|h| (h.hunk_index, h)).collect();
    if by_id.len() != hunks.len() {
        return Err(bad("duplicate hunk index"));
    }
    let mut picks = HashMap::new();
    for s in selections {
        if picks.insert(s.hunk_index, s).is_some() {
            return Err(bad("duplicate selection"));
        }
        let h = by_id
            .get(&s.hunk_index)
            .ok_or_else(|| bad("hunk index outside diff"))?;
        if let Some(ranges) = &s.lines {
            if ranges.is_empty()
                || ranges.iter().any(|r| {
                    r.start > r.end
                        || r.end >= h.lines.len()
                        || !h.lines[r.start..=r.end]
                            .iter()
                            .any(|l| l.kind != RawLineKind::Context)
                })
            {
                return Err(bad("empty or invalid line range"));
            }
        }
    }
    let (old, new) = (lines(base), lines(work));
    let source = if revert { &new } else { &old };
    let (mut cursor, mut result) = (0, vec![]);
    for h in hunks {
        let (start, count) = if revert {
            (h.new_start, h.new_count)
        } else {
            (h.old_start, h.old_count)
        };
        let start = offset(start, count)?;
        let end = start
            .checked_add(count)
            .ok_or_else(|| bad("range overflow"))?;
        if start < cursor || end > source.len() {
            return Err(bad("overlapping or invalid hunk"));
        }
        for bytes in &source[cursor..start] {
            result.extend_from_slice(bytes);
        }
        let selected = picks.get(&h.hunk_index);
        for (i, line) in h.lines.iter().enumerate() {
            for (coordinate, blob) in [(line.old_line, &old), (line.new_line, &new)] {
                if let Some(n) = coordinate {
                    if n == 0 || blob.get(n - 1).copied() != Some(line.raw_bytes.as_slice()) {
                        return Err(bad("hunk bytes do not match blob"));
                    }
                }
            }
            let chosen = selected.is_some_and(|s| {
                s.lines
                    .as_ref()
                    .is_none_or(|rs| rs.iter().any(|r| r.start <= i && i <= r.end))
            });
            let apply = chosen != revert;
            if match line.kind {
                RawLineKind::Context => true,
                RawLineKind::Removed => !apply,
                RawLineKind::Added => apply,
            } {
                result.extend_from_slice(&line.raw_bytes);
            }
        }
        cursor = end;
    }
    for bytes in &source[cursor..] {
        result.extend_from_slice(bytes);
    }
    Ok(result)
}

pub(super) fn partial(
    repo: &RepoContext,
    p: &Path,
    old: Option<&str>,
    e: &super::ChangeEntry,
    hs: &[HunkSelection],
) -> WtResult<Vec<u8>> {
    use super::{
        commit_op::{command, commit_error},
        synthesize_partial_bytes,
    };
    if e.is_symlink
        || e.is_submodule
        || [e.old_mode, e.new_mode]
            .iter()
            .any(|m| matches!(m, Some(0o120000 | 0o160000)))
    {
        return Err(commit_error(
            "partial selection requires a regular text file",
        ));
    }
    check_filter(p, &e.rel_path)?;
    let (a, raw, _) = inspect_raw_hunks(repo, p, old, e.old_path.as_deref(), &e.rel_path)?;
    let tmp = tempfile::tempdir().map_err(|e| WtError::io(p, e))?;
    let idx = tmp.path().join("canonical");
    let output = super::commit_op::input(
        p,
        &idx,
        &["hash-object", "-w", "--path", &e.rel_path, "--stdin"],
        &raw,
    )?;
    if !output.status.success() {
        return Err(commit_error(String::from_utf8_lossy(&output.stderr)));
    }
    let oid = super::commit_op::text(output.stdout)?;
    let b = command(p, None, &["cat-file", "blob", &oid])?;
    let hunks = canonical_hunks(repo, p, &a, &b)?;
    if a.contains(&0) || b.contains(&0) {
        return Err(commit_error("partial selection refuses binary content"));
    }
    synthesize_partial_bytes(&a, &b, &hunks, hs)
}

pub(super) fn check_filter(p: &Path, path: &str) -> WtResult<()> {
    use super::commit_op::{command, commit_error};
    let attr = command(p, None, &["check-attr", "-z", "filter", "--", path])?;
    let driver = attr
        .split(|b| *b == 0)
        .nth(2)
        .ok_or_else(|| commit_error("invalid filter attribute"))?;
    let driver = std::str::from_utf8(driver).map_err(commit_error)?;
    if !matches!(driver, "unspecified" | "unset" | "") {
        // --get-all reveals configured values preceding preview's empty overrides.
        for suffix in ["clean", "process"] {
            let out = crate::run_git(
                p,
                &["config", "--get-all", &format!("filter.{driver}.{suffix}")],
                &[],
                None,
            )?;
            if out.success && out.stdout.split(|b| *b == b'\n').any(|l| !l.is_empty()) {
                return Err(commit_error(
                    "partial selection refuses an active clean filter",
                ));
            }
            if !matches!(out.status_code, Some(0 | 1)) {
                return Err(commit_error("could not inspect clean filter"));
            }
        }
    }
    Ok(())
}

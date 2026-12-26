#![deny(unsafe_code)]
//! Resolve immutable blob ids before checking sizes and reading bytes.
use super::*;
use vibe_wt::{RepoContext, WtError, WtResult, git_client as git};
fn bad(reason: &str) -> WtError {
    WtError::MergePrecondition {
        reason: reason.into(),
    }
}
fn blob(repo: &RepoContext, root: &Path, rev: &str, path: &str, limit: usize) -> WtResult<Vec<u8>> {
    let listing = if rev.is_empty() {
        repo.git(
            root,
            &[
                "--literal-pathspecs",
                "ls-files",
                "--stage",
                "-z",
                "--",
                path,
            ],
        )?
    } else {
        repo.git(
            root,
            &["--literal-pathspecs", "ls-tree", "-z", rev, "--", path],
        )?
    };
    if !listing.success {
        return Err(bad("cannot resolve diff side"));
    }
    if listing.stdout.is_empty() {
        return Ok(vec![]);
    }
    let (meta, name) = std::str::from_utf8(&listing.stdout)
        .ok()
        .and_then(|s| s.split_once('\t'))
        .ok_or_else(|| bad("invalid blob listing"))?;
    if name.strip_suffix('\0') != Some(path) {
        return Err(bad("expected a single leaf"));
    }
    let fields = meta.split_whitespace().collect::<Vec<_>>();
    let oid = match fields.as_slice() {
        [_, oid, "0"] if rev.is_empty() => *oid,
        [_, "blob", oid] => *oid,
        _ => return Err(bad("unresolved index entry")),
    };
    let size = repo.git_checked(root, &["cat-file", "-s", oid])?;
    if size.parse::<usize>().unwrap_or(usize::MAX) > limit {
        return Err(bad("raw diff exceeds byte limit"));
    }
    let out = repo.git(root, &["cat-file", "blob", oid])?;
    if !out.success {
        return Err(bad("cannot read blob"));
    }
    if fields[0] == "120000" {
        return Ok([b"symlink -> ".as_slice(), &out.stdout].concat());
    }
    Ok(out.stdout)
}
pub(super) fn read(
    pair: DiffPair,
    repo: &RepoContext,
    root: &Path,
    head: Option<&str>,
    old: Option<&str>,
    path: &str,
    limit: usize,
) -> WtResult<(Vec<u8>, Vec<u8>, Vec<RawHunk>)> {
    let disk_path = root.join(path);
    if pair != DiffPair::HeadIndex && disk_path.is_symlink() {
        let base = match (pair, head) {
            (DiffPair::IndexDisk, _) => blob(repo, root, "", path, limit)?,
            (_, Some(rev)) => blob(repo, root, rev, old.unwrap_or(path), limit)?,
            (_, None) => Vec::new(),
        };
        let target = dv::link_text(&disk_path).map_err(|_| bad("cannot read symlink"))?;
        return Ok((base, target, vec![]));
    }
    if pair == DiffPair::HeadDisk {
        return git::inspect_raw_hunks_bounded(repo, root, head, old, path, limit);
    }
    let index = blob(repo, root, "", path, limit)?;
    let (a, b) = if pair == DiffPair::HeadIndex {
        let base = match head {
            Some(rev) => blob(repo, root, rev, old.unwrap_or(path), limit)?,
            None => vec![],
        };
        (base, index)
    } else {
        let (_, disk, _) = git::inspect_raw_hunks_bounded(repo, root, None, None, path, limit)?;
        (index, disk)
    };
    let hunks = git::canonical_hunks(repo, root, &a, &b)?;
    Ok((a, b, hunks))
}
// Join both layers on their common index coordinates. Empty ranges denote gaps.
pub(super) fn overlaps(
    pair: DiffPair,
    repo: &RepoContext,
    root: &Path,
    head: Option<&str>,
    old: Option<&str>,
    path: &str,
    limit: usize,
    hunks: &[RawHunk],
) -> WtResult<BTreeSet<usize>> {
    let reverse = pair == DiffPair::HeadIndex;
    let other = if reverse {
        DiffPair::IndexDisk
    } else {
        DiffPair::HeadIndex
    };
    let (_, _, opposite) = read(other, repo, root, head, old, path, limit)?;
    let span = |h: &RawHunk, new: bool| {
        let (start, n) = if new {
            (h.new_start, h.new_count)
        } else {
            (h.old_start, h.old_count)
        };
        let lo = start.saturating_sub(usize::from(n != 0));
        (lo, lo + n)
    };
    let mut partial = BTreeSet::new();
    for h in hunks {
        let (lo, hi) = span(h, reverse);
        let i = opposite.partition_point(|o| span(o, !reverse).1 < lo);
        if opposite.get(i).is_some_and(|o| span(o, !reverse).0 <= hi) {
            partial.insert(h.hunk_index);
        }
    }
    Ok(partial)
}

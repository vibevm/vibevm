#![deny(unsafe_code)]
//! Three-way preflight. Only the private copy of the old index is modified.
use super::{
    commit_op::{command, commit_error as bad},
    staging_op::{Entry, blob, hash_blob, tree, write_entry},
    *,
};
use std::{collections::BTreeMap, fs};
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum IndexMergeStatus {
    Clean,
    Conflict,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct IndexMergeConflict {
    pub path: String,
    pub range: Option<(usize, usize)>,
    pub reason: String,
    pub remedy: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct IndexMergeReport {
    pub status: IndexMergeStatus,
    pub base: Option<String>,
    pub candidate: String,
    pub absorbed: Vec<String>,
    pub preserved: Vec<String>,
    pub conflicts: Vec<IndexMergeConflict>,
}
impl std::fmt::Display for IndexMergeReport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for c in &self.conflicts {
            write!(f, "{} {:?}: {}; {}; ", c.path, c.range, c.reason, c.remedy)?;
        }
        Ok(())
    }
}
fn entries(p: &Path, rev: &str) -> WtResult<BTreeMap<String, Entry>> {
    let data = command(p, None, &["ls-tree", "-rz", rev])?;
    let mut map = BTreeMap::new();
    for row in data.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        let (meta, path) = std::str::from_utf8(row)
            .map_err(bad)?
            .split_once('\t')
            .ok_or_else(|| bad("malformed tree"))?;
        let mut parts = meta.split_whitespace();
        let mode = parts.next().ok_or_else(|| bad("missing mode"))?.into();
        let oid = parts.nth(1).ok_or_else(|| bad("missing oid"))?.into();
        map.insert(path.into(), Entry { mode, oid });
    }
    Ok(map)
}
/// Compute a report without modifying the supplied index file.
pub fn compute_index_merge(
    repo: &RepoContext,
    base_head: Option<&str>,
    candidate_tree: &str,
    old_index: &Path,
) -> WtResult<IndexMergeReport> {
    let p = root(repo)?;
    let tmp = tempfile::tempdir().map_err(|e| WtError::io(&p, e))?;
    let next = tmp.path().join("next");
    fs::copy(old_index, &next).map_err(|e| WtError::io(old_index, e))?;
    merge(repo, base_head, candidate_tree, &next)
}
pub(super) fn merge(
    repo: &RepoContext,
    base: Option<&str>,
    candidate: &str,
    next: &Path,
) -> WtResult<IndexMergeReport> {
    let p = &root(repo)?;
    let h = base
        .map(|rev| entries(p, rev))
        .transpose()?
        .unwrap_or_default();
    let n = entries(p, candidate)?;
    let i = entries(p, &tree(p, next)?)?;
    let mut r = IndexMergeReport {
        status: IndexMergeStatus::Clean,
        base: base.map(str::to_owned),
        candidate: candidate.into(),
        absorbed: vec![],
        preserved: vec![],
        conflicts: vec![],
    };
    let mut updates = vec![];
    for path in h
        .keys()
        .chain(n.keys())
        .chain(i.keys())
        .collect::<std::collections::BTreeSet<_>>()
    {
        let (a, b, c) = (h.get(path), n.get(path), i.get(path));
        if a == b {
            if a != c {
                r.preserved.push(path.clone())
            }
            continue;
        }
        if b == c {
            r.absorbed.push(path.clone());
            continue;
        }
        if a == c {
            updates.push((path, b.cloned()));
            continue;
        }
        let mut range = None;
        let reason = match (a, b, c) {
            (Some(x), Some(y), Some(z)) if x.regular() && y.regular() && z.regular() => {
                let mode = if x.mode == y.mode { &z.mode } else { &y.mode };
                let oid = if x.oid == y.oid {
                    Some(z.oid.clone())
                } else if x.oid == z.oid || y.oid == z.oid {
                    Some(y.oid.clone())
                } else {
                    let (base, ours, theirs) = (blob(p, a)?, blob(p, b)?, blob(p, c)?);
                    if [&base, &ours, &theirs].iter().any(|v| v.contains(&0)) {
                        None
                    } else {
                        merge_text(repo, p, &base, &ours, &theirs, &mut range)?
                            .map(|v| hash_blob(p, next, &v))
                            .transpose()?
                    }
                };
                if let Some(oid) = oid {
                    let e = Entry {
                        mode: mode.clone(),
                        oid,
                    };
                    if Some(&e) == b {
                        r.absorbed.push(path.clone())
                    } else {
                        r.preserved.push(path.clone())
                    }
                    updates.push((path, Some(e)));
                    continue;
                }
                "overlapping content or divergent binary changes"
            }
            (None, _, _) => "different additions",
            (_, None, _) | (_, _, None) => "delete/modify",
            _ => "divergent type, symlink or gitlink",
        };
        r.status = IndexMergeStatus::Conflict;
        r.conflicts.push(IndexMergeConflict {
            path: path.clone(),
            range,
            reason: reason.into(),
            remedy: "unstage the conflicting change or change the selection".into(),
        });
    }
    if r.conflicts.is_empty() {
        updates.sort_by_key(|(_, e)| e.is_some());
        for (path, e) in updates {
            write_entry(p, next, path, e.as_ref())?;
        }
        tree(p, next)?;
    }
    Ok(r)
}
// U0 separates adjacent changes that merge-file intentionally groups together.
fn merge_text(
    repo: &RepoContext,
    p: &Path,
    base: &[u8],
    ours: &[u8],
    theirs: &[u8],
    range: &mut Option<(usize, usize)>,
) -> WtResult<Option<Vec<u8>>> {
    let mut edits = vec![];
    for bytes in [ours, theirs] {
        for h in patch_synth::canonical_hunks(repo, p, base, bytes)? {
            let start = if h.old_count == 0 {
                h.old_start
            } else {
                h.old_start - 1
            };
            let replacement = h
                .lines
                .into_iter()
                .filter(|l| l.kind == RawLineKind::Added)
                .flat_map(|l| l.raw_bytes)
                .collect::<Vec<_>>();
            edits.push((start, start + h.old_count, replacement));
        }
    }
    edits.sort();
    edits.dedup();
    let lines = base.split_inclusive(|b| *b == 10).collect::<Vec<_>>();
    let mut result = vec![];
    let mut pos = 0;
    let mut gap = None;
    for (start, end, repl) in edits {
        if start < pos || gap == Some(start) && start == end {
            *range = Some((start + 1, end.max(pos).max(start + 1)));
            break;
        }
        for l in &lines[pos..start] {
            result.extend_from_slice(l)
        }
        result.extend(repl);
        pos = end;
        gap = (start == end).then_some(start);
    }
    if range.is_none() {
        for l in &lines[pos..] {
            result.extend_from_slice(l)
        }
        return Ok(Some(result));
    }
    let tmp = tempfile::tempdir().map_err(|e| WtError::io(p, e))?;
    for (name, data) in [("ours", ours), ("base", base), ("theirs", theirs)] {
        let path = tmp.path().join(name);
        fs::write(&path, data).map_err(|e| WtError::io(path, e))?;
    }
    let out = crate::run_git(
        tmp.path(),
        &["merge-file", "-p", "ours", "base", "theirs"],
        &[],
        None,
    )?;
    match out.status_code {
        Some(0) => Ok(Some(out.stdout)),
        Some(1..=127) => Ok(None),
        _ => Err(bad(String::from_utf8_lossy(&out.stderr))),
    }
}

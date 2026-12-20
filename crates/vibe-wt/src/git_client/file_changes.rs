#![deny(unsafe_code)]
//! Disk-based, read-only editor and commit projection. No buffer coordinates.
use super::hunk_key::{Base, ObjectFormat};
pub use super::hunk_key::{Fingerprint, HunkKey};
use super::{
    ChangelistStore, PlaceChangelists, RAW_HUNK_HARD_BYTES, RawHunk, git, invalid, patch_synth,
    root, safe_path,
};
pub use crate::config::CommitMode;
use crate::{RepoContext, WtError, WtResult};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::Read,
    path::Path,
};

/// Zero-based half-open interval. A deletion ends at an actual gap.
pub type LineRange = std::ops::Range<usize>;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileChanges {
    pub place_id: String,
    pub path: String,
    pub old_path: Option<String>,
    pub revision: ChangeSnapshotRevision,
    pub mode: CommitMode,
    pub active_list_id: String,
    pub availability: ChangeAvailability,
    pub hunks: Vec<HunkChangeStatus>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangeSnapshotRevision {
    pub head_oid: Option<String>,
    pub index_digest: Fingerprint,
    pub disk_digest: Option<Fingerprint>,
    pub store_revision: u64,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChangeAvailability {
    Clean,
    Tracked,
    UntrackedWholeFile,
    BinaryOrOversize,
    Conflicted,
    Unavailable(String),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HunkChangeStatus {
    pub key: HunkKey,
    pub head: LineRange,
    pub index: LineRange,
    pub disk: LineRange,
    pub kind: ChangeKind,
    pub stage: ChangeStage,
    pub list: Option<ChangeListInfo>,
    pub edited_while_inactive: bool,
    pub runs: Vec<ChangeLineRun>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeKind {
    Added,
    Modified,
    DeletedBetween,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeStage {
    Unstaged,
    Staged,
    Partial,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangeListInfo {
    pub id: String,
    pub name: String,
    pub color_slot: u8,
    pub inactive: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangeLineRun {
    pub head: LineRange,
    pub index: LineRange,
    pub disk: LineRange,
    pub kind: ChangeKind,
    pub stage: RunStage,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RunStage {
    Staged,
    Unstaged,
}

fn head(repo: &RepoContext, p: &Path) -> WtResult<Option<String>> {
    let out = repo.git(
        p,
        &[
            "--no-optional-locks",
            "rev-parse",
            "--verify",
            "--quiet",
            "HEAD^{commit}",
        ],
    )?;
    if out.success {
        return Ok(Some(out.stdout_trimmed()));
    }
    let branch = git(repo, p, &["symbolic-ref", "HEAD"])?;
    let name = std::str::from_utf8(&branch).map_err(invalid)?.trim();
    let exists = repo.git(p, &["show-ref", "--verify", "--quiet", name])?;
    if exists.status_code != Some(1) {
        return Err(invalid("cannot resolve HEAD"));
    }
    Ok(None)
}

fn entry(row: &[u8]) -> WtResult<(u32, &str)> {
    if row.is_empty() {
        return Ok((0, ""));
    }
    let header = row.split(|b| *b == 9).next().unwrap();
    let mut fields = std::str::from_utf8(header)
        .map_err(invalid)?
        .split_whitespace();
    let mode = u32::from_str_radix(fields.next().unwrap_or_default(), 8).map_err(invalid)?;
    let oid = fields
        .find(|f| matches!(f.len(), 40 | 64))
        .ok_or_else(|| invalid("missing object id"))?;
    Ok((mode, oid))
}
fn rename(repo: &RepoContext, p: &Path, commit: &str, path: &str) -> WtResult<Option<String>> {
    // Pathspec filtering before rename detection would discard the source.
    let raw = git(
        repo,
        p,
        &[
            "diff",
            "--cached",
            "--no-ext-diff",
            "--no-textconv",
            "--name-status",
            "-z",
            "-M",
            "--diff-filter=R",
            commit,
            "--",
        ],
    )?;
    for row in raw.split(|b| *b == 0).collect::<Vec<_>>().chunks_exact(3) {
        if row[2] == path.as_bytes() {
            return Ok(Some(std::str::from_utf8(row[1]).map_err(invalid)?.into()));
        }
    }
    Ok(None)
}
fn blob(repo: &RepoContext, p: &Path, oid: &str) -> WtResult<Option<Vec<u8>>> {
    if oid.is_empty() {
        return Ok(Some(vec![]));
    }
    let size = git(repo, p, &["cat-file", "-s", oid])?;
    if std::str::from_utf8(&size)
        .map_err(invalid)?
        .trim()
        .parse::<u64>()
        .map_err(invalid)?
        > RAW_HUNK_HARD_BYTES as u64
    {
        return Ok(None);
    }
    Ok(Some(git(repo, p, &["cat-file", "blob", oid])?))
}
fn disk(path: &Path, _index: u32) -> WtResult<(u32, Option<Vec<u8>>)> {
    let m = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((0, Some(vec![]))),
        Err(e) => return Err(WtError::io(path, e)),
    };
    if !m.is_file() {
        return Ok((0o120000, None));
    }
    #[cfg(unix)]
    let mode = if std::os::unix::fs::PermissionsExt::mode(&m.permissions()) & 0o111 != 0 {
        0o100755
    } else {
        0o100644
    };
    #[cfg(not(unix))]
    let mode = _index.max(0o100644);
    if m.len() > RAW_HUNK_HARD_BYTES as u64 {
        return Ok((mode, None));
    }
    let mut bytes = Vec::new();
    crate::ops_trash::open_regular_nofollow(path, false, None)?
        .take(RAW_HUNK_HARD_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| WtError::io(path, e))?;
    Ok((mode, (bytes.len() <= RAW_HUNK_HARD_BYTES).then_some(bytes)))
}

/// Pin Git objects by id, read disk once and reject drift across the read.
pub fn file_changes(
    repo_root: &Path,
    place_id: &str,
    repo_rel_path: &str,
) -> WtResult<FileChanges> {
    crate::git::audit::without_preview_writes(|| {
        inspect(repo_root, place_id, repo_rel_path, None).map(|p| p.file)
    })
}
pub(super) struct Projection {
    pub file: FileChanges,
    pub work: Vec<HunkKey>,
    pub unstaged: Vec<LineRange>,
}
pub(super) fn inspect(
    repo_root: &Path,
    id: &str,
    path: &str,
    explicit: Option<&Path>,
) -> WtResult<Projection> {
    let mut work_keys = Vec::new();
    let mut unstaged = Vec::new();
    use ChangeAvailability::*;
    let repo = &RepoContext::discover(repo_root)?;
    let p = &root(repo)?;
    let leaf = safe_path(p, path)?;
    let store = ChangelistStore::new(&repo.git_common_dir);
    let view = store.checkout_place(id, p, false)?;
    let env = crate::WtEnv::from_process();
    let settings = env
        .vibe_settings
        .or_else(|| env.home.map(|p| p.join(".vibe")))
        .map(|p| p.join("settings.toml"))
        .unwrap_or_default();
    let settings = explicit.unwrap_or(&settings);
    let mode = crate::config::resolve_git_settings(&repo.git_common_dir, &settings)?.commit_mode;
    let commit = head(repo, p)?;
    let index = || git(repo, p, &["ls-files", "--stage", "-z", "--", path]);
    let rows = index()?;
    let conflict = !git(repo, p, &["ls-files", "-u", "-z", "--", path])?.is_empty();
    let (im, ioid) = entry(&rows)?;
    let mut old_path = None;
    let mut tree = vec![];
    if let Some(c) = &commit {
        let read = |name: &str| git(repo, p, &["ls-tree", "-z", c, "--", name]);
        tree = read(path)?;
        if tree.is_empty() && im != 0 && !conflict {
            old_path = rename(repo, p, c, path)?;
            if let Some(old) = &old_path {
                tree = read(old)?;
            }
        }
    }
    let (hm, hoid) = entry(&tree)?;
    let (wm, bytes) = disk(&leaf, im)?;
    if rows != index()?
        || commit != head(repo, p)?
        || view != store.checkout_place(id, p, false)?
        || mode != crate::config::resolve_git_settings(&repo.git_common_dir, &settings)?.commit_mode
    {
        return Err(invalid("stale file change snapshot"));
    }
    let revision = ChangeSnapshotRevision {
        head_oid: commit,
        index_digest: Fingerprint::source(im, &rows),
        disk_digest: bytes
            .as_ref()
            .filter(|_| wm != 0)
            .map(|w| Fingerprint::source(wm, w)),
        store_revision: view.revision,
    };
    let mut result = FileChanges {
        place_id: id.into(),
        path: path.into(),
        old_path,
        revision,
        mode,
        active_list_id: view.active_id.clone(),
        availability: BinaryOrOversize,
        hunks: vec![],
    };
    result.availability = if conflict {
        Conflicted
    } else if [hm, im, wm]
        .iter()
        .any(|m| !matches!(m, 0 | 0o100644 | 0o100755))
    {
        Unavailable("not a regular file".into())
    } else if hm == 0 && im == 0 && wm == 0 {
        Unavailable("path not found".into())
    } else if let (Some(h), Some(i), Some(w)) = (blob(repo, p, hoid)?, blob(repo, p, ioid)?, bytes)
    {
        if [&h, &i, &w].iter().any(|b| b.contains(&0)) {
            BinaryOrOversize
        } else if hm == 0 && im == 0 {
            UntrackedWholeFile
        } else if h == i && i == w && hm == im && im == wm && result.old_path.is_none() {
            Clean
        } else {
            let diff = |a: &[u8], b: &[u8]| {
                if a == b {
                    Ok(vec![])
                } else {
                    patch_synth::canonical_hunks(repo, p, a, b)
                }
            };
            let hi = diff(&h, &i)?;
            let iw = diff(&i, &w)?;
            let hw = diff(&h, &w)?;
            let staged = keys(path, hoid, &h, &i, &hi)?;
            let work = keys(path, hoid, &h, &w, &hw)?;
            work_keys = work.clone();
            unstaged = iw.iter().map(|r| range(r, true)).collect();
            result.hunks = project(path, view, &hi, &iw, &hw, staged, work)?;
            Tracked
        }
    } else {
        BinaryOrOversize
    };
    Ok(Projection {
        file: result,
        work: work_keys,
        unstaged,
    })
}

fn keys(path: &str, oid: &str, a: &[u8], b: &[u8], raw: &[RawHunk]) -> WtResult<Vec<HunkKey>> {
    let base = if oid.is_empty() {
        Base::Absent
    } else {
        Base::Blob {
            algorithm: if oid.len() == 40 {
                ObjectFormat::Sha1
            } else {
                ObjectFormat::Sha256
            },
            oid: (0..oid.len())
                .step_by(2)
                .map(|n| u8::from_str_radix(&oid[n..n + 2], 16).map_err(invalid))
                .collect::<WtResult<_>>()?,
        }
    };
    let headers: String = raw
        .iter()
        .map(|r| {
            format!(
                "@@ -{},{} +{},{} @@\n",
                r.old_start, r.old_count, r.new_start, r.new_count
            )
        })
        .collect();
    HunkKey::from_u0(path.as_bytes(), base, headers.as_bytes(), a, b)
}
fn range(r: &RawHunk, new: bool) -> LineRange {
    let (start, len) = if new {
        (r.new_start, r.new_count)
    } else {
        (r.old_start, r.old_count)
    };
    let pos = start - usize::from(len != 0);
    pos..pos + len
}
fn kind(a: &LineRange, b: &LineRange) -> ChangeKind {
    if b.is_empty() {
        ChangeKind::DeletedBetween
    } else if a.is_empty() {
        ChangeKind::Added
    } else {
        ChangeKind::Modified
    }
}
// Map boundaries through unchanged spans. Inside a replacement retain the
// complete opposite span; a coincident insertion fills an empty gap only.
fn translate(src: &LineRange, edits: &[RawHunk], reverse: bool) -> LineRange {
    let edge = |x: usize, end: bool| {
        let n = edits.partition_point(|r| {
            let a = range(r, reverse);
            a.end < x || (a.end == x && (!a.is_empty() || (!end && !src.is_empty())))
        });
        if let Some(r) = edits.get(n) {
            let a = range(r, reverse);
            let b = range(r, !reverse);
            if x > a.start || (src.is_empty() && a.is_empty() && x == a.start) {
                return if end { b.end } else { b.start };
            }
        }
        if n == 0 {
            x
        } else {
            let r = &edits[n - 1];
            range(r, !reverse).end + (x - range(r, reverse).end)
        }
    };
    edge(src.start, false)..edge(src.end, true)
}
fn overlaps(a: &LineRange, b: &LineRange) -> bool {
    a.start < b.end && b.start < a.end || a.is_empty() && a == b
}
fn project(
    path: &str,
    mut view: PlaceChangelists,
    hi: &[RawHunk],
    iw: &[RawHunk],
    hw: &[RawHunk],
    staged: Vec<HunkKey>,
    work: Vec<HunkKey>,
) -> WtResult<Vec<HunkChangeStatus>> {
    let mut keys = work.clone();
    let seen: HashSet<_> = work.iter().cloned().collect();
    keys.extend(staged.iter().filter(|k| !seen.contains(*k)).cloned());
    let prior: HashSet<_> = view
        .anchors
        .iter()
        .map(|a| a.key.clone())
        .chain(view.lists.iter().flat_map(|l| l.hunks.iter().cloned()))
        .collect();
    let anchored = prior.iter().any(|k| k.path == path.as_bytes());
    view.reconcile(&[path.into()], &keys)?;
    let mut owners = HashMap::new();
    for (n, l) in view.lists.iter().enumerate() {
        for k in &l.hunks {
            owners.insert(
                k,
                ChangeListInfo {
                    id: l.id.clone(),
                    name: l.name.clone(),
                    color_slot: l.color_slot.unwrap_or((n % 6 + 1) as u8),
                    inactive: l.id != view.active_id,
                },
            );
        }
    }
    let mut runs = Vec::new();
    for r in hi {
        let (head, index) = (range(r, false), range(r, true));
        runs.push(ChangeLineRun {
            kind: kind(&head, &index),
            disk: translate(&index, iw, false),
            head,
            index,
            stage: RunStage::Staged,
        });
    }
    for r in iw {
        let (index, disk) = (range(r, false), range(r, true));
        runs.push(ChangeLineRun {
            kind: kind(&index, &disk),
            head: translate(&index, hi, true),
            index,
            disk,
            stage: RunStage::Unstaged,
        });
    }
    let mut out = vec![];
    let mut used = vec![false; hi.len()];
    for (n, (r, key)) in hw.iter().zip(work).chain(hi.iter().zip(staged)).enumerate() {
        let fallback = n >= hw.len();
        if fallback && used[n - hw.len()] {
            continue;
        }
        let head = range(r, false);
        let other = range(r, true);
        let disk = if fallback {
            translate(&other, iw, false)
        } else {
            other.clone()
        };
        let mut selected = vec![];
        // Each layer is monotone in all three coordinate spaces. Restrict
        // the search to candidates touching this parent on either side.
        for (offset, layer) in [(0, &runs[..hi.len()]), (hi.len(), &runs[hi.len()..])] {
            let start =
                layer.partition_point(|r| r.head.end < head.start && r.disk.end < disk.start);
            for (pos, run) in layer.iter().enumerate().skip(start) {
                if run.head.start > head.end && run.disk.start > disk.end {
                    break;
                }
                let j = offset + pos;
                if overlaps(&head, &run.head)
                    || overlaps(&disk, &run.disk)
                    || fallback
                        && (j == n - hw.len() || j >= hi.len() && overlaps(&other, &run.index))
                {
                    if j < hi.len() {
                        used[j] = true;
                    }
                    selected.push(run.clone());
                }
            }
        }
        selected.sort_by_key(|r| (r.disk.start, r.stage));
        let s = selected.iter().any(|r| r.stage == RunStage::Staged);
        let u = selected.iter().any(|r| r.stage == RunStage::Unstaged);
        let stage = match (s, u) {
            (true, true) => ChangeStage::Partial,
            (true, false) => ChangeStage::Staged,
            (false, true) => ChangeStage::Unstaged,
            _ => return Err(invalid("unmapped change")),
        };
        let index = selected.iter().fold(usize::MAX..0, |a, b| {
            a.start.min(b.index.start)..a.end.max(b.index.end)
        });
        let list = owners.get(&key).cloned();
        let edited_while_inactive =
            list.as_ref().is_some_and(|l| l.inactive) && anchored && !prior.contains(&key);
        out.push(HunkChangeStatus {
            key,
            kind: kind(&head, &other),
            head,
            index,
            disk,
            stage,
            list,
            edited_while_inactive,
            runs: selected,
        });
    }
    out.sort_by_key(|h| (h.disk.start, h.head.start));
    Ok(out)
}

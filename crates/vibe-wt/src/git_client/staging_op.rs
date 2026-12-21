#![deny(unsafe_code)]
//! Prepare a complete replacement index under Git's own create-new lock.
use super::{
    commit_op::{command, commit_error as bad, input, text},
    *,
};
use std::{
    collections::HashSet,
    fs,
    io::{ErrorKind, Write},
};

/// One-based U0 hunks or inclusive file lines (old for removals, new for additions).
/// Empty selectors mean the entire literal path. Pass both endpoints of a rename.
#[derive(Default, Debug, Clone)]
pub struct StageSelection {
    pub path: String,
    pub hunks: Vec<usize>,
    pub lines: Vec<LineRange>,
}

pub(crate) struct IndexGuard {
    index: PathBuf,
    lock: PathBuf,
    file: Option<fs::File>,
    pub prior: Option<Vec<u8>>,
}
impl Drop for IndexGuard {
    fn drop(&mut self) {
        if self.file.take().is_some() {
            let _ = fs::remove_file(&self.lock);
        }
    }
}
pub(super) fn optional_bytes(path: &Path) -> WtResult<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(WtError::io(path, e)),
    }
}
impl IndexGuard {
    pub(crate) fn acquire(p: &Path, dry: bool) -> WtResult<Self> {
        let index = p.join(text(command(
            p,
            None,
            &["rev-parse", "--git-path", "index"],
        )?)?);
        let lock = index.with_file_name("index.lock");
        let busy = || WtError::GitIndexLocked { path: lock.clone() };
        let file = if dry {
            if lock.try_exists().map_err(|e| WtError::io(&lock, e))? {
                return Err(busy());
            }
            None
        } else {
            Some(
                fs::OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .open(&lock)
                    .map_err(|e| {
                        if e.kind() == ErrorKind::AlreadyExists {
                            busy()
                        } else {
                            WtError::io(&lock, e)
                        }
                    })?,
            )
        };
        let mut guard = Self {
            index,
            lock,
            file,
            prior: None,
        };
        guard.prior = optional_bytes(&guard.index)?;
        let unmerged = command(p, None, &["ls-files", "-u", "-z"])?;
        if !unmerged.is_empty() {
            let paths = unmerged
                .split(|b| *b == 0)
                .filter_map(|s| s.splitn(2, |b| *b == 9).nth(1))
                .map(String::from_utf8_lossy)
                .collect::<std::collections::BTreeSet<_>>();
            return Err(bad(format!("resolve unmerged paths first: {paths:?}")));
        }
        if !text(command(p, None, &["rev-parse", "--shared-index-path"])?)?.is_empty() {
            return Err(bad("split index is unsupported"));
        }
        Ok(guard)
    }
    pub(super) fn copy(&self, p: &Path, dst: &Path) -> WtResult<()> {
        if let Some(b) = &self.prior {
            fs::write(dst, b).map_err(|e| WtError::io(dst, e))?;
            // Preserve Git's racy-clean cutoff: a newly timestamped copy can
            // otherwise hide same-size changes made in the index write tick.
            if let Some(time) = self.modified()? {
                fs::OpenOptions::new()
                    .write(true)
                    .open(dst)
                    .and_then(|f| f.set_modified(time))
                    .map_err(|e| WtError::io(dst, e))?;
            }
        } else {
            command(p, Some(dst), &["read-tree", "--empty"])?;
        }
        Ok(())
    }
    pub(super) fn verify(&self) -> WtResult<()> {
        if optional_bytes(&self.index)? != self.prior {
            return Err(bad("index changed during operation"));
        }
        Ok(())
    }
    pub(super) fn modified(&self) -> WtResult<Option<std::time::SystemTime>> {
        if self.prior.is_none() {
            return Ok(None);
        }
        fs::metadata(&self.index)
            .and_then(|m| m.modified())
            .map(Some)
            .map_err(|e| WtError::io(&self.index, e))
    }
    // Restoring raw bytes without the original mtime defeats Git racy-clean checks.
    pub(super) fn set_modified(&self, time: std::time::SystemTime) -> WtResult<()> {
        self.file
            .as_ref()
            .ok_or_else(|| bad("read-only index"))?
            .set_modified(time)
            .map_err(|e| WtError::io(&self.lock, e))
    }
    pub(super) fn prepare(&mut self, b: &[u8]) -> WtResult<()> {
        let f = self.file.as_mut().ok_or_else(|| bad("read-only index"))?;
        f.write_all(b)
            .and_then(|_| f.sync_all())
            .map_err(|e| WtError::io(&self.lock, e))
    }
    pub(super) fn publish(&mut self, present: bool) -> WtResult<()> {
        self.verify()?;
        if self.file.is_none() {
            return Err(bad("read-only index"));
        }
        if present {
            fs::rename(&self.lock, &self.index).map_err(|e| WtError::io(&self.index, e))?;
            self.file = None;
        } else if self.prior.is_some() {
            fs::remove_file(&self.index).map_err(|e| WtError::io(&self.index, e))?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Entry {
    pub mode: String,
    pub oid: String,
}
impl Entry {
    pub fn regular(&self) -> bool {
        matches!(self.mode.as_str(), "100644" | "100755")
    }
}
pub(super) fn read_entry(p: &Path, idx: &Path, path: &str) -> WtResult<Option<Entry>> {
    let bytes = command(p, Some(idx), &["ls-files", "-s", "-z", "--", path])?;
    if bytes.is_empty() {
        return Ok(None);
    }
    let (prefix, leaf) = std::str::from_utf8(&bytes)
        .map_err(bad)?
        .split_once('\t')
        .ok_or_else(|| bad("invalid index entry"))?;
    if leaf != format!("{path}\0") {
        return Err(bad("expected a single leaf"));
    }
    let mut parts = prefix.split_whitespace();
    Ok(Some(Entry {
        mode: parts.next().ok_or_else(|| bad("missing mode"))?.into(),
        oid: parts.next().ok_or_else(|| bad("missing oid"))?.into(),
    }))
}
pub(super) fn write_entry(p: &Path, idx: &Path, path: &str, e: Option<&Entry>) -> WtResult<()> {
    if let Some(e) = e {
        command(
            p,
            Some(idx),
            &[
                "update-index",
                "--add",
                "--cacheinfo",
                &format!("{},{},{path}", e.mode, e.oid),
            ],
        )?;
    } else {
        command(
            p,
            Some(idx),
            &["update-index", "--force-remove", "--", path],
        )?;
    }
    Ok(())
}
pub(super) fn blob(p: &Path, e: Option<&Entry>) -> WtResult<Vec<u8>> {
    match e {
        Some(e) => command(p, None, &["cat-file", "blob", &e.oid]),
        None => Ok(vec![]),
    }
}
pub(super) fn hash_blob(p: &Path, idx: &Path, b: &[u8]) -> WtResult<String> {
    let o = input(p, idx, &["hash-object", "-w", "--stdin"], b)?;
    if !o.status.success() {
        return Err(bad(String::from_utf8_lossy(&o.stderr)));
    }
    text(o.stdout)
}
pub(super) fn tree(p: &Path, idx: &Path) -> WtResult<String> {
    text(command(p, Some(idx), &["write-tree"])?)
}

pub fn stage_selection(root: &Path, selections: &[StageSelection]) -> WtResult<Vec<String>> {
    change(root, selections, false, None)
}
pub fn unstage_selection(root: &Path, selections: &[StageSelection]) -> WtResult<Vec<String>> {
    change(root, selections, true, None)
}
pub(super) fn change(
    path: &Path,
    selections: &[StageSelection],
    reverse: bool,
    expected: Option<&accept_op::Snapshot>,
) -> WtResult<Vec<String>> {
    if selections.is_empty() {
        return Err(bad("empty selection"));
    }
    let repo = crate::git::audit::without_preview_writes(|| RepoContext::discover(path))?;
    let p = &root(&repo)?;
    let _lease = crate::lease::acquire_mutation_lease_guard(
        &repo.git_common_dir,
        p,
        "wait for worktree release",
    )?;
    let _gate = crate::ops_promote::journal::lease(&repo.git_common_dir)?;
    let mut guard = IndexGuard::acquire(p, false)?;
    let tmp = tempfile::tempdir().map_err(|e| WtError::io(p, e))?;
    prepare(&repo, p, &guard, tmp.path(), selections, reverse, expected)?;
    let idx = &tmp.path().join("next");
    guard.prepare(&fs::read(idx).map_err(|e| WtError::io(idx, e))?)?;
    guard.publish(true)?;
    Ok(selections.iter().map(|s| s.path.clone()).collect())
}

#[derive(Debug, serde::Serialize)]
pub struct StagePreviewEntry {
    #[serde(skip)]
    pub hunk_keys: Vec<HunkKey>,
    pub path: String,
    pub hunks: Vec<usize>,
    pub lines: Vec<std::ops::RangeInclusive<usize>>,
}

/// Run the writer's validation against a private index and object directory.
pub fn preview_stage_selection(
    root: &Path,
    selections: &[StageSelection],
    reverse: bool,
) -> WtResult<Vec<StagePreviewEntry>> {
    crate::git::audit::without_preview_writes(|| {
        if selections.is_empty() {
            return Err(bad("empty selection"));
        }
        let repo = RepoContext::discover(root)?;
        let p = &super::root(&repo)?;
        let guard = IndexGuard::acquire(p, true)?;
        let tmp = tempfile::tempdir().map_err(|e| WtError::io(p, e))?;
        let _objects = commit_support::PreviewObjects::enter(&repo.git_common_dir, tmp.path())?;
        let keys = prepare(&repo, p, &guard, tmp.path(), selections, reverse, None)?;
        guard.verify()?;
        Ok(selections
            .iter()
            .zip(keys)
            .map(|(s, hunk_keys)| StagePreviewEntry {
                hunk_keys,
                path: s.path.clone(),
                hunks: s.hunks.clone(),
                lines: s.lines.iter().map(|r| r.start..=r.end).collect(),
            })
            .collect())
    })
}
fn prepare(
    repo: &RepoContext,
    p: &Path,
    guard: &IndexGuard,
    tmp: &Path,
    selections: &[StageSelection],
    reverse: bool,
    expected: Option<&accept_op::Snapshot>,
) -> WtResult<Vec<Vec<HunkKey>>> {
    let mut keys = Vec::new();
    let preview = guard.file.is_none();
    let idx = &tmp.join("next");
    let target = &tmp.join("target");
    guard.copy(p, idx)?;
    let head = optional_git(repo, p, &["rev-parse", "--verify", "HEAD^{commit}"])?;
    if reverse {
        command(
            p,
            Some(target),
            &["read-tree", head.as_deref().unwrap_or("--empty")],
        )?;
    } else {
        guard.copy(p, target)?;
    }
    let mut seen = HashSet::new();
    for s in selections {
        let name = relative(&s.path)?;
        if !seen.insert(name) {
            return Err(bad("duplicate path"));
        }
        let current = read_entry(p, idx, name)?;
        if !reverse {
            if !s.hunks.is_empty() || !s.lines.is_empty() {
                patch_synth::check_filter(p, name)?;
            }
            let leaf = safe_path(p, name)?;
            if leaf.symlink_metadata().is_ok_and(|m| m.is_dir())
                && current.as_ref().is_none_or(|e| e.mode != "160000")
            {
                return Err(bad("expected leaf path"));
            }
            command(p, Some(target), &["add", "-A", "--", name])?;
        }
        let other = read_entry(p, target, name)?;
        if current == other {
            return Err(bad(format!("stale or unchanged path: {name}")));
        }
        let whole = s.hunks.is_empty() && s.lines.is_empty();
        if whole && !preview {
            write_entry(p, idx, name, other.as_ref())?;
            continue;
        }
        let (a, b) = if reverse {
            (other.as_ref(), current.as_ref())
        } else {
            (current.as_ref(), other.as_ref())
        };
        let base_oid = a.map_or("", |e| e.oid.as_str());
        let regular = a.into_iter().chain(b).all(Entry::regular);
        if whole {
            let mut selected = Vec::new();
            if regular {
                let (old, new) = (blob(p, a)?, blob(p, b)?);
                if !old.contains(&0) && !new.contains(&0) {
                    let hunks = patch_synth::canonical_hunks(repo, p, &old, &new)?;
                    selected = live::keys(name, base_oid, &old, &new, &hunks)?;
                }
            }
            keys.push(selected);
            write_entry(p, idx, name, other.as_ref())?;
            continue;
        }
        if !regular {
            return Err(bad("partial selection requires regular files"));
        }
        let (old, new) = (blob(p, a)?, blob(p, b)?);
        if old.contains(&0) || new.contains(&0) {
            return Err(bad("partial binary selection"));
        }
        let hunks = patch_synth::canonical_hunks(repo, p, &old, &new)?;
        if !s.lines.is_empty() {
            let count = |bytes: &[u8]| {
                bytes.iter().filter(|&&b| b == b'\n').count()
                    + usize::from(!bytes.is_empty() && !bytes.ends_with(b"\n"))
            };
            let limit = count(&old).max(count(&new));
            if s.lines.iter().any(|r| r.end > limit) {
                return Err(bad("line range exceeds file length"));
            }
        }
        let picks = select(s, &hunks)?;
        if preview {
            let all = live::keys(name, base_oid, &old, &new, &hunks)?;
            keys.push(
                picks
                    .iter()
                    .map(|pick| all[pick.hunk_index].clone())
                    .collect(),
            );
        }
        let bytes = if reverse {
            synthesize_reverted_bytes(&old, &new, &hunks, &picks)?
        } else {
            synthesize_partial_bytes(&old, &new, &hunks, &picks)?
        };
        if other.is_none() && bytes.is_empty() && reverse {
            write_entry(p, idx, name, None)?;
        } else {
            let mode = current
                .as_ref()
                .or(other.as_ref())
                .ok_or_else(|| bad("missing entry"))?
                .mode
                .clone();
            write_entry(
                p,
                idx,
                name,
                Some(&Entry {
                    mode,
                    oid: hash_blob(p, idx, &bytes)?,
                }),
            )?;
        }
    }
    if head != optional_git(repo, p, &["rev-parse", "--verify", "HEAD^{commit}"])? {
        return Err(bad("HEAD changed"));
    }
    if let Some(snapshot) = expected {
        snapshot.validate(p)?;
    }
    Ok(keys)
}
fn select(s: &StageSelection, hunks: &[RawHunk]) -> WtResult<Vec<HunkSelection>> {
    let mut picks = vec![];
    let mut seen = HashSet::new();
    for &n in &s.hunks {
        if n == 0 || n > hunks.len() || !seen.insert(n) {
            return Err(bad(format!(
                "invalid or duplicate one-based hunk {n}; expected 1..={}",
                hunks.len()
            )));
        }
        picks.push(HunkSelection {
            hunk_index: n - 1,
            lines: None,
        });
    }
    let mut hit = vec![false; s.lines.len()];
    for h in hunks {
        let mut lines = vec![];
        for (i, l) in h.lines.iter().enumerate() {
            let n = l
                .new_line
                .or(l.old_line)
                .ok_or_else(|| bad("missing line"))?;
            for (j, r) in s.lines.iter().enumerate() {
                if r.start > 0 && (r.start..=r.end).contains(&n) {
                    hit[j] = true;
                    lines.push(LineRange { start: i, end: i });
                }
            }
        }
        if !lines.is_empty() && !seen.contains(&(h.hunk_index + 1)) {
            picks.push(HunkSelection {
                hunk_index: h.hunk_index,
                lines: Some(lines),
            });
        }
    }
    if hit.contains(&false) {
        return Err(bad("invalid or stale one-based line range"));
    }
    Ok(picks)
}

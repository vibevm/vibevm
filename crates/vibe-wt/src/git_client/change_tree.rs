#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

use super::{invalid, relative, safe_path};
use crate::ops_trash::{
    MAX_CACHE_SCAN_ENTRIES, STRICT_DEP_CACHE_DIRS, has_valid_cachedir_tag,
    is_protected_secret_or_config_path,
};
use crate::{RepoContext, WtError, WtResult};
use std::{fs, io::Read, path::Path};

/// Primary status; staged and unstaged flags preserve mixed status.
/// ```
/// let _ = vibe_wt::git_client::ChangeKind::Modified;
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    /// Index-only change.
    Staged,
    /// Modified content.
    Modified,
    /// Added tracked path.
    Added,
    /// Deleted tracked path.
    Deleted,
    /// Renamed tracked path.
    Renamed,
    /// Untracked path.
    Untracked,
    /// Ignored personal content.
    IgnoredOwn,
    /// Collapsed ignored cache directory.
    IgnoredCache,
}
/// One status row, measured without following links.
/// ```
/// let _: Option<vibe_wt::git_client::ChangeEntry> = None;
/// ```
#[derive(Debug, Clone)]
pub struct ChangeEntry {
    /// Original path of a rename or copy.
    pub old_path: Option<String>,
    /// HEAD mode.
    pub old_mode: Option<u32>,
    /// Working tree or index mode.
    pub new_mode: Option<u32>,
    /// Either side is a gitlink.
    pub is_submodule: bool,
    /// Mixed staging in the real index.
    pub staged_outside_vwt: bool,
    /// Validated POSIX relative path.
    pub rel_path: String,
    /// Primary classification.
    pub kind: ChangeKind,
    /// Index differs from HEAD.
    pub staged: bool,
    /// Working content differs from index.
    pub unstaged: bool,
    /// Leaf size or bounded cache aggregate.
    pub size_bytes: Option<u64>,
    /// Real directory, never a link to one.
    pub is_dir: bool,
    /// Symbolic link itself.
    pub is_symlink: bool,
    /// Collapsed cache classification.
    pub is_cache: bool,
    /// Evidence for cache classification.
    pub cache_reason: Option<String>,
    /// Bounded number of non-directory cache entries.
    pub collapsed_file_count: Option<usize>,
}
/// Deterministically ordered inventory.
/// ```
/// assert!(vibe_wt::git_client::ChangeTree::default().entries.is_empty());
/// ```
#[derive(Debug, Clone, Default)]
pub struct ChangeTree {
    /// Rows sorted by relative path.
    pub entries: Vec<ChangeEntry>,
    /// A bounded directory scan reached its limit.
    pub scan_truncated: bool,
}
impl ChangeTree {
    /// Inspect tracked and outside-Git paths without index refresh.
    /// ```
    /// let _ = vibe_wt::git_client::ChangeTree::inspect;
    /// ```
    pub fn inspect(repo: &RepoContext, worktree_root: &Path) -> WtResult<Self> {
        Self::inspect_index(repo, worktree_root, None)
    }
    pub(super) fn inspect_index(
        repo: &RepoContext,
        worktree_root: &Path,
        index: Option<&Path>,
    ) -> WtResult<Self> {
        crate::git::audit::without_preview_writes(|| {
            let raw = super::commit_op::command(
                worktree_root,
                index,
                &[
                    "status",
                    "--porcelain=v1",
                    "-z",
                    "--ignored=matching",
                    "--untracked-files=all",
                ],
            )?;
            let (head_modes, index_modes) = modes(repo, worktree_root, index)?;
            let mut records = raw.split(|b| *b == 0).filter(|r| !r.is_empty());
            let mut tree = Self::default();
            while let Some(record) = records.next() {
                if record.len() < 4 || record[2] != b' ' {
                    return Err(invalid("malformed status record"));
                }
                let (x, y) = (record[0], record[1]);
                let path = std::str::from_utf8(&record[3..])
                    .map_err(invalid)?
                    .trim_end_matches('/');
                relative(path)?;
                let old_path = if matches!(x, b'R' | b'C') || matches!(y, b'R' | b'C') {
                    let old = std::str::from_utf8(
                        records
                            .next()
                            .ok_or_else(|| invalid("missing rename source"))?,
                    )
                    .map_err(invalid)?;
                    Some(relative(old)?.to_owned())
                } else {
                    None
                };
                let kind = match (x, y) {
                    (b'?', b'?') => ChangeKind::Untracked,
                    (b'!', b'!') => ChangeKind::IgnoredOwn,
                    (b'R' | b'C', _) | (_, b'R' | b'C') => ChangeKind::Renamed,
                    (b'D', _) | (_, b'D') => ChangeKind::Deleted,
                    (b'A', _) => ChangeKind::Added,
                    (_, b' ') => ChangeKind::Staged,
                    _ => ChangeKind::Modified,
                };
                let mut e = entry(worktree_root, path, kind)?;
                e.staged = !matches!(x, b' ' | b'?' | b'!');
                e.unstaged = !matches!(y, b' ' | b'?' | b'!');
                e.staged_outside_vwt = e.staged && e.unstaged;
                e.old_mode = head_modes.get(old_path.as_deref().unwrap_or(path)).copied();
                e.new_mode = index_modes.get(path).copied();
                e.old_path = old_path;
                e.is_submodule = e.old_mode == Some(0o160000) || e.new_mode == Some(0o160000);
                if e.is_submodule {
                    e.is_cache = false;
                    e.cache_reason = None;
                    e.kind = kind;
                } else {
                    e.new_mode = disk_mode(&safe_path(worktree_root, path)?, e.new_mode)?;
                }
                if e.is_cache {
                    let (leaves, truncated) = walk(worktree_root, path)?;
                    e.size_bytes = Some(
                        leaves
                            .iter()
                            .filter(|e| !e.is_dir)
                            .filter_map(|e| e.size_bytes)
                            .sum(),
                    );
                    e.collapsed_file_count = Some(leaves.iter().filter(|e| !e.is_dir).count());
                    tree.scan_truncated |= truncated;
                }
                tree.entries.push(e);
            }
            tree.entries.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
            Ok(tree)
        })
    }
}
type Modes = std::collections::BTreeMap<String, u32>;
fn modes(repo: &RepoContext, root: &Path, index: Option<&Path>) -> WtResult<(Modes, Modes)> {
    let mut old = Modes::new();
    let mut new = Modes::new();
    let staged = super::commit_op::command(root, index, &["ls-files", "--stage", "-z"])?;
    for r in staged.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        let (meta, path) = std::str::from_utf8(r)
            .map_err(invalid)?
            .split_once('\t')
            .ok_or_else(|| invalid("malformed index mode"))?;
        relative(path)?;
        let mode = u32::from_str_radix(meta.split_whitespace().next().unwrap_or(""), 8)
            .map_err(invalid)?;
        new.insert(path.into(), mode);
    }
    if super::optional_git(
        repo,
        root,
        &["rev-parse", "--verify", "--quiet", "HEAD^{commit}"],
    )?
    .is_some()
    {
        let raw = super::commit_op::command(
            root,
            index,
            &["diff-index", "--raw", "-z", "--no-renames", "HEAD", "--"],
        )?;
        let mut records = raw.split(|b| *b == 0).filter(|r| !r.is_empty());
        while let Some(meta) = records.next() {
            let path = std::str::from_utf8(
                records
                    .next()
                    .ok_or_else(|| invalid("missing raw diff path"))?,
            )
            .map_err(invalid)?;
            relative(path)?;
            let meta = std::str::from_utf8(meta).map_err(invalid)?;
            let mode = u32::from_str_radix(
                meta.split_whitespace()
                    .next()
                    .unwrap_or("")
                    .trim_start_matches(':'),
                8,
            )
            .map_err(invalid)?;
            if mode != 0 {
                old.insert(path.into(), mode);
            }
        }
    }
    Ok((old, new))
}
fn disk_mode(path: &Path, index: Option<u32>) -> WtResult<Option<u32>> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_symlink() => Ok(Some(0o120000)),
        Ok(m) if m.is_file() => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                Ok(Some(if m.permissions().mode() & 0o111 != 0 {
                    0o100755
                } else {
                    0o100644
                }))
            }
            #[cfg(not(unix))]
            {
                Ok(Some(index.unwrap_or(0o100644)))
            }
        }
        Ok(_) => Ok(index),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(WtError::io(path, e)),
    }
}
fn entry(root: &Path, rel: &str, kind: ChangeKind) -> WtResult<ChangeEntry> {
    let path = safe_path(root, rel)?;
    let meta = match fs::symlink_metadata(&path) {
        Ok(m) => Some(m),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(WtError::io(&path, e)),
    };
    let is_dir = meta.as_ref().is_some_and(|m| m.is_dir());
    let cache_reason = if kind == ChangeKind::IgnoredOwn
        && is_dir
        && !is_protected_secret_or_config_path(Path::new(rel))
    {
        if has_valid_cachedir_tag(&path) {
            Some("CACHEDIR.TAG".into())
        } else if rel == "target" {
            Some("target/".into())
        } else if STRICT_DEP_CACHE_DIRS.contains(&rel.rsplit('/').next().unwrap_or("")) {
            Some("strict cache dir".into())
        } else {
            None
        }
    } else {
        None
    };
    Ok(ChangeEntry {
        old_path: None,
        old_mode: None,
        new_mode: None,
        is_submodule: false,
        staged_outside_vwt: false,
        rel_path: rel.into(),
        kind: if cache_reason.is_some() {
            ChangeKind::IgnoredCache
        } else {
            kind
        },
        staged: false,
        unstaged: false,
        size_bytes: meta.as_ref().map(fs::Metadata::len),
        is_dir,
        is_symlink: meta.as_ref().is_some_and(|m| m.is_symlink()),
        is_cache: cache_reason.is_some(),
        cache_reason,
        collapsed_file_count: None,
    })
}
// Stack of directory iterators bounds memory even for extremely wide directories.
fn walk(root: &Path, rel: &str) -> WtResult<(Vec<ChangeEntry>, bool)> {
    let start = safe_path(root, rel)?;
    let mut stack = vec![fs::read_dir(&start).map_err(|e| WtError::io(&start, e))?];
    let mut out = vec![];
    let mut count = 0;
    while let Some(dir) = stack.last_mut() {
        let Some(next) = dir.next() else {
            stack.pop();
            continue;
        };
        if count >= MAX_CACHE_SCAN_ENTRIES {
            return Ok((out, true));
        }
        count += 1;
        let p = next.map_err(|e| WtError::io(&start, e))?.path();
        let rel = p
            .strip_prefix(root)
            .map_err(invalid)?
            .to_str()
            .ok_or_else(|| invalid("non-UTF-8 path"))?
            .replace(std::path::MAIN_SEPARATOR, "/");
        let e = entry(root, &rel, ChangeKind::IgnoredOwn)?;
        if e.is_dir {
            stack.push(fs::read_dir(&p).map_err(|e| WtError::io(&p, e))?);
        }
        out.push(e);
    }
    Ok((out, count >= MAX_CACHE_SCAN_ENTRIES))
}
/// Outside-Git comparison outcome.
/// ```
/// let _ = vibe_wt::git_client::OutsideGitDiffKind::New;
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutsideGitDiffKind {
    /// Missing at the destination.
    New,
    /// Destination content or kind differs.
    Changed,
}
/// Carry-picker row for content outside Git.
/// ```
/// let _: Option<vibe_wt::git_client::OutsideGitDiffEntry> = None;
/// ```
#[derive(Debug, Clone)]
pub struct OutsideGitDiffEntry {
    /// Relative leaf or collapsed cache directory.
    pub rel_path: String,
    /// Comparison outcome.
    pub kind: OutsideGitDiffKind,
    /// Source size, aggregated for caches.
    pub size_bytes: u64,
    /// Real directory.
    pub is_dir: bool,
    /// Symbolic link.
    pub is_symlink: bool,
    /// Collapsed cache row.
    pub is_cache: bool,
    /// Cache evidence.
    pub cache_reason: Option<String>,
    /// Bounded cache leaf count.
    pub collapsed_file_count: Option<usize>,
}
/// Compare non-Git leaves; ordinary ignored directories expand without link traversal.
/// ```
/// let _ = vibe_wt::git_client::diff_outside_git_against_target;
/// ```
pub fn diff_outside_git_against_target(
    repo: &RepoContext,
    source_root: &Path,
    target_root: Option<&Path>,
) -> WtResult<Vec<OutsideGitDiffEntry>> {
    let mut entries = vec![];
    for e in ChangeTree::inspect(repo, source_root)?.entries {
        if !matches!(
            e.kind,
            ChangeKind::Untracked | ChangeKind::IgnoredOwn | ChangeKind::IgnoredCache
        ) {
            continue;
        }
        if e.is_dir && !e.is_cache {
            let (mut leaves, truncated) = walk(source_root, &e.rel_path)?;
            if truncated {
                return Err(invalid("outside-Git scan exceeded entry limit"));
            }
            leaves.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
            let mut collapsed: Vec<String> = vec![];
            for mut leaf in leaves.iter().cloned() {
                if collapsed
                    .iter()
                    .any(|p| leaf.rel_path.starts_with(&format!("{p}/")))
                {
                    continue;
                }
                if leaf.is_cache {
                    let prefix = format!("{}/", leaf.rel_path);
                    let children: Vec<_> = leaves
                        .iter()
                        .filter(|e| !e.is_dir && e.rel_path.starts_with(&prefix))
                        .collect();
                    leaf.size_bytes = Some(children.iter().filter_map(|e| e.size_bytes).sum());
                    leaf.collapsed_file_count = Some(children.len());
                    collapsed.push(leaf.rel_path.clone());
                }
                if !leaf.is_dir || leaf.is_cache {
                    entries.push(leaf);
                }
            }
        } else {
            entries.push(e);
        }
    }
    let mut out = vec![];
    for e in entries {
        let kind = match target_root {
            None => OutsideGitDiffKind::New,
            Some(target) => {
                let dest = safe_path(target, &e.rel_path)?;
                match fs::symlink_metadata(&dest) {
                    Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                        OutsideGitDiffKind::New
                    }
                    Err(err) => return Err(WtError::io(dest, err)),
                    Ok(_) if identical(source_root, target, &e.rel_path)? => continue,
                    Ok(_) => OutsideGitDiffKind::Changed,
                }
            }
        };
        out.push(OutsideGitDiffEntry {
            rel_path: e.rel_path,
            kind,
            size_bytes: e.size_bytes.unwrap_or(0),
            is_dir: e.is_dir,
            is_symlink: e.is_symlink,
            is_cache: e.is_cache,
            cache_reason: e.cache_reason,
            collapsed_file_count: e.collapsed_file_count,
        });
    }
    out.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    Ok(out)
}
fn identical(a: &Path, b: &Path, rel: &str) -> WtResult<bool> {
    let (a_path, b_path) = (safe_path(a, rel)?, safe_path(b, rel)?);
    let am = fs::symlink_metadata(&a_path).map_err(|e| WtError::io(&a_path, e))?;
    let bm = match fs::symlink_metadata(&b_path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(WtError::io(&b_path, e)),
    };
    if am.file_type() != bm.file_type() {
        return Ok(false);
    }
    if am.is_symlink() {
        return Ok(fs::read_link(&a_path).map_err(|e| WtError::io(&a_path, e))?
            == fs::read_link(&b_path).map_err(|e| WtError::io(&b_path, e))?);
    }
    if am.is_dir() {
        let (aa, at) = walk(a, rel)?;
        let (bb, bt) = walk(b, rel)?;
        if at || bt {
            return Err(invalid("cache comparison exceeded entry limit"));
        }
        let ap: std::collections::BTreeSet<_> = aa
            .iter()
            .map(|e| (&e.rel_path, e.is_dir, e.is_symlink))
            .collect();
        let bp: std::collections::BTreeSet<_> = bb
            .iter()
            .map(|e| (&e.rel_path, e.is_dir, e.is_symlink))
            .collect();
        if ap != bp {
            return Ok(false);
        }
        for (path, is_dir, _) in ap {
            if !is_dir && !identical(a, b, path)? {
                return Ok(false);
            }
        }
        return Ok(true);
    }
    if !am.is_file() || am.len() != bm.len() {
        return Ok(false);
    }
    let mut af = crate::ops_trash::open_regular_nofollow(&a_path, false, None)?;
    let mut bf = crate::ops_trash::open_regular_nofollow(&b_path, false, None)?;
    let (mut ab, mut bb) = ([0; 8192], [0; 8192]);
    loop {
        let n = af.read(&mut ab).map_err(|e| WtError::io(&a_path, e))?;
        if n == 0 {
            return Ok(bf.read(&mut bb).map_err(|e| WtError::io(&b_path, e))? == 0);
        }
        if bf.read_exact(&mut bb[..n]).is_err() || ab[..n] != bb[..n] {
            return Ok(false);
        }
    }
}

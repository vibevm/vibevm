//! Preflight links into worktrees scheduled for removal.
#![deny(unsafe_code)]
use crate::{
    error::{WtError, WtResult},
    git::{RepoContext, canonicalize_with_parents, strip_verbatim_prefix},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeSet, VecDeque},
    ffi::OsString,
    fs,
    io::ErrorKind,
    path::{Component, MAIN_SEPARATOR_STR, Path, PathBuf},
};

/// First donor crossed by a surviving worktree link.
/// ```
/// let _ = Vec::<vibe_wt::borrow_guard::SymlinkBorrower>::new();
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, PartialOrd, Ord)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct SymlinkBorrower {
    pub borrower_worktree: PathBuf,
    pub borrower_branch: Option<String>,
    pub borrower_rel_path: PathBuf,
    pub donor_worktree: PathBuf,
    pub resolved_target: PathBuf,
}
enum PathToken {
    CurDir,
    ParentDir,
    RootDir,
    Prefix(OsString),
    Normal(OsString),
}
fn tokenize_path(p: &Path) -> Vec<PathToken> {
    let clean = strip_verbatim_prefix(p);
    clean
        .components()
        .map(|c| match c {
            Component::CurDir => PathToken::CurDir,
            Component::ParentDir => PathToken::ParentDir,
            Component::RootDir => PathToken::RootDir,
            Component::Prefix(p) => PathToken::Prefix(p.as_os_str().to_owned()),
            Component::Normal(p) => PathToken::Normal(p.to_owned()),
        })
        .collect()
}
fn append_remaining_display_suffix(mut matched: PathBuf, queue: &VecDeque<PathToken>) -> PathBuf {
    for token in queue {
        match token {
            PathToken::CurDir => continue,
            PathToken::Normal(seg) => matched.push(seg),
            _ => break,
        }
    }
    matched
}
fn walk_candidate_for_donor(
    borrower_root: &Path,
    rel_path: &Path,
    removing_roots: &[PathBuf],
) -> WtResult<Option<(PathBuf, PathBuf)>> {
    resolve(
        canonicalize_with_parents(borrower_root),
        tokenize_path(rel_path).into(),
        0,
        removing_roots,
        &borrower_root.join(rel_path),
    )
}
fn resolve(
    mut cur: PathBuf,
    mut queue: VecDeque<PathToken>,
    mut hops: usize,
    removing_roots: &[PathBuf],
    source: &Path,
) -> WtResult<Option<(PathBuf, PathBuf)>> {
    let donor_at = |path: &Path| removing_roots.iter().find(|d| path.starts_with(d));
    while let Some(token) = queue.pop_front() {
        match token {
            PathToken::CurDir => continue,
            PathToken::ParentDir => {
                cur.pop();
                if let Some(donor) = donor_at(&cur).filter(|_| hops > 0) {
                    return Ok(Some((
                        donor.clone(),
                        append_remaining_display_suffix(cur, &queue),
                    )));
                }
            }
            PathToken::Prefix(p) => cur = PathBuf::from(p),
            PathToken::RootDir => {
                if !cur.as_os_str().is_empty()
                    && matches!(cur.components().next(), Some(Component::Prefix(_)))
                {
                    cur.push(MAIN_SEPARATOR_STR);
                } else {
                    cur = PathBuf::from(MAIN_SEPARATOR_STR);
                }
            }
            PathToken::Normal(part) => {
                let next = cur.join(part);
                let donor = donor_at(&next);
                if let Some(d) = donor.filter(|_| hops > 0) {
                    return Ok(Some((
                        d.clone(),
                        append_remaining_display_suffix(next, &queue),
                    )));
                }
                match fs::symlink_metadata(&next) {
                    Err(e) if e.kind() != ErrorKind::NotFound => return Err(WtError::io(&next, e)),
                    Ok(m) if vibe_reflink::is_symlink_or_junction(&m) => {
                        hops += 1;
                        if hops > 40 {
                            return Err(WtError::InvalidInput {
                                field: "symlink".into(),
                                reason: format!(
                                    "symlink chain exceeded 40 hops from `{}`",
                                    source.display()
                                ),
                            });
                        }
                        let target = strip_verbatim_prefix(
                            &fs::read_link(&next).map_err(|e| WtError::io(&next, e))?,
                        );
                        if target.is_absolute() {
                            cur = PathBuf::new();
                        }
                        for t in tokenize_path(&target).into_iter().rev() {
                            queue.push_front(t);
                        }
                    }
                    // A real nested checkout (or missing path) isn't a borrowing link.
                    _ if hops == 0 && donor.is_some() => return Ok(None),
                    _ => cur = next,
                }
            }
        }
    }
    Ok(None)
}
fn literal(s: &str) -> Option<PathBuf> {
    let s = s.trim();
    let p = Path::new(s);
    (!s.is_empty()
        && !s.starts_with('#')
        && !s.contains(['*', '?', '[', ']'])
        && p.components()
            .all(|c| matches!(c,Component::Normal(n) if n!=".git")))
    .then(|| p.to_owned())
}
fn candidates(root: &Path, configured: &[String]) -> WtResult<BTreeSet<PathBuf>> {
    let mut paths: BTreeSet<_> = configured.iter().filter_map(|s| literal(s)).collect();
    match fs::read_dir(root) {
        Ok(entries) => {
            for entry in entries {
                let name = entry.map_err(|e| WtError::io(root, e))?.file_name();
                if name != ".git" {
                    paths.insert(name.into());
                }
            }
        }
        Err(e) if e.kind() == ErrorKind::NotFound => (),
        Err(e) => return Err(WtError::io(root, e)),
    }
    let include = root.join(".worktreeinclude");
    match fs::symlink_metadata(&include) {
        Ok(m) if m.is_file() && !vibe_reflink::is_symlink_or_junction(&m) => {
            let text = fs::read_to_string(&include).map_err(|e| WtError::io(&include, e))?;
            paths.extend(text.lines().filter_map(literal));
        }
        Ok(_) => (),
        Err(e) if e.kind() == ErrorKind::NotFound => (),
        Err(e) => return Err(WtError::io(&include, e)),
    }
    Ok(paths)
}
/// Scan direct children and literal hydration candidates in surviving checkouts.
/// ```
/// let _ = vibe_wt::borrow_guard::find_incoming_symlink_borrowers;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn find_incoming_symlink_borrowers(
    repo: &RepoContext,
    removing_worktrees: &[PathBuf],
    configured_hydrate_paths: &[String],
) -> WtResult<Vec<SymlinkBorrower>> {
    let removing_roots: Vec<_> = removing_worktrees
        .iter()
        .map(|p| canonicalize_with_parents(p))
        .collect();
    if removing_roots.is_empty() {
        return Ok(vec![]);
    }
    let mut hits = BTreeSet::new();
    for w in repo.list_worktrees()? {
        if w.is_bare {
            continue;
        }
        let root = canonicalize_with_parents(&w.path);
        if removing_roots.iter().any(|d| root.starts_with(d)) {
            continue;
        }
        for rel in candidates(&root, configured_hydrate_paths)? {
            if let Some((donor_worktree, resolved_target)) =
                walk_candidate_for_donor(&root, &rel, &removing_roots)?
            {
                hits.insert(SymlinkBorrower {
                    borrower_worktree: root.clone(),
                    borrower_branch: w.branch.clone(),
                    borrower_rel_path: rel,
                    donor_worktree,
                    resolved_target,
                });
            }
        }
    }
    Ok(hits.into_iter().collect())
}
/// Refuse removal with borrowing paths and a recovery action.
/// ```
/// let _ = vibe_wt::borrow_guard::ensure_no_incoming_symlink_borrowers;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn ensure_no_incoming_symlink_borrowers(
    repo: &RepoContext,
    target_label: &str,
    removing_worktrees: &[PathBuf],
    configured_hydrate_paths: &[String],
) -> WtResult<()> {
    let hits = find_incoming_symlink_borrowers(repo, removing_worktrees, configured_hydrate_paths)?;
    if hits.is_empty() {
        return Ok(());
    }
    let borrowers = hits
        .iter()
        .map(|h| {
            let label = h
                .borrower_branch
                .clone()
                .unwrap_or_else(|| h.borrower_worktree.display().to_string());
            let rel = h
                .resolved_target
                .strip_prefix(&h.donor_worktree)
                .unwrap_or(&h.resolved_target);
            format!(
                "{label}:{} -> {target_label}:{}",
                h.borrower_rel_path.display(),
                rel.display()
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    Err(WtError::IncomingSymlinkBorrowers {
        target: target_label.into(),
        borrowers,
        remedy: format!(
            "run `vwt -C {} init --force` in the borrowing worktree to materialize its own copy (or `vwt remove {target_label} --reparent` / `vwt remove {target_label} --recursive` when borrowers are child worktrees)",
            hits[0].borrower_worktree.display()
        ),
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retains_suffix_until_parent() {
        let d = PathBuf::from("donor");
        let (_, target) = resolve(
            PathBuf::new(),
            tokenize_path(Path::new("donor/cache/sub/../other")).into(),
            1,
            &[d.clone()],
            &d,
        )
        .unwrap()
        .unwrap();
        assert_eq!(target, d.join("cache/sub"));
    }
    #[cfg(windows)]
    #[test]
    fn preserves_prefix_after_expansion() {
        for root in [r"C:\", r"\\srv\share\"] {
            let d = Path::new(root).join("donor");
            let p = d.join("sub");
            assert_eq!(
                resolve(
                    PathBuf::new(),
                    tokenize_path(&p).into(),
                    1,
                    &[d.clone()],
                    &p
                )
                .unwrap(),
                Some((d, p))
            );
        }
    }
}

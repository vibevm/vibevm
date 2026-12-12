//! Re-read repository topology at execution time; the display cache is never an authority.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use anyhow::{Context, Result, bail, ensure};
use std::{
    collections::HashSet,
    ffi::OsStr,
    fs,
    path::{Component, Path, PathBuf},
};
use vibe_reflink::is_symlink_or_junction as link;
pub(super) fn name(n: &OsStr) -> Result<()> {
    let p = Path::new(n);
    ensure!(
        matches!(p.components().next(),Some(Component::Normal(v)) if v==n)
            && !n.to_string_lossy().contains(['/', '\\', ':']),
        "Expected one native name"
    );
    Ok(())
}
pub(super) fn location(p: &Path) -> Result<PathBuf> {
    let n = p.file_name().context("refusing filesystem root")?;
    Ok(p.parent()
        .context("missing parent")?
        .canonicalize()?
        .join(n))
}
fn protected(p: &Path) -> anyhow::Error {
    anyhow::anyhow!(
        "Protected Git worktree or administration path {}; use vwt remove",
        p.display()
    )
}
fn marker(p: &Path) -> bool {
    p.file_name()
        .is_some_and(|s| s.eq_ignore_ascii_case(".git"))
}
pub(super) fn exists(p: &Path) -> Result<bool> {
    match fs::symlink_metadata(p) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}
fn admin(p: &Path) -> Result<bool> {
    Ok(exists(&p.join("HEAD"))? && (exists(&p.join("objects"))? || exists(&p.join("commondir"))?))
}
pub(super) fn check(p: &Path, roots: &[PathBuf]) -> Result<()> {
    let target = location(p)?;
    if target.ancestors().any(marker) {
        return Err(protected(p));
    }
    let meta = fs::symlink_metadata(&target)?;
    let mut seen = HashSet::new();
    let registry = registered_roots();
    for scope in roots
        .iter()
        .chain(std::iter::once(&target))
        .chain(registry.iter())
    {
        for dir in scope.ancestors() {
            if (link(&meta) && dir == target) || !dir.is_dir() {
                continue;
            }
            if admin(dir)? && target.starts_with(dir) {
                return Err(protected(p));
            }
            if !(exists(&dir.join(".git"))? || admin(dir)?) {
                continue;
            }
            let repo =
                vibe_wt::RepoContext::discover(dir).context("cannot verify Git inventory")?;
            if !seen.insert(repo.git_common_dir.clone()) {
                continue;
            }
            let common = repo.git_common_dir.canonicalize()?;
            if common.starts_with(&target) || target.starts_with(&common) {
                return Err(protected(p));
            }
            for w in repo.list_worktrees()? {
                let worktree = w.path.canonicalize().unwrap_or(w.path);
                if worktree.starts_with(&target) {
                    return Err(protected(p));
                }
            }
        }
    }
    if link(&meta) || !meta.is_dir() {
        return Ok(());
    }
    let mut stack = vec![target];
    while let Some(d) = stack.pop() {
        if admin(&d)? {
            return Err(protected(&d));
        }
        for e in fs::read_dir(d)? {
            let e = e?;
            let path = e.path();
            if marker(&path) {
                return Err(protected(&path));
            }
            let meta = fs::symlink_metadata(&path)?;
            if meta.is_dir() && !link(&meta) {
                stack.push(path)
            }
        }
    }
    Ok(())
}
fn registered_roots() -> Vec<PathBuf> {
    dirs::config_dir()
        .and_then(|d| vibe_wt::RepoRegistry::load(&d.join("vwt/repos.toml")).ok())
        .into_iter()
        .flat_map(|r| r.repos)
        .flat_map(|r| [r.repo_root, r.git_common_dir])
        .filter(|p| p.is_absolute())
        .collect()
}
pub(super) fn check_batch(src: &[PathBuf], dst: Option<&Path>) -> Result<()> {
    let mut targets = Vec::new();
    if let Some(dir) = dst {
        for p in src {
            targets.push(dir.join(p.file_name().context("missing name")?));
        }
    }
    check_batch_containment(src, &targets)?;
    for t in targets {
        ensure!(!exists(&t)?, "Destination exists: {}", t.display());
    }
    Ok(())
}
pub(super) fn check_batch_containment(src: &[PathBuf], dst: &[PathBuf]) -> Result<()> {
    ensure!(!src.is_empty(), "Nothing selected");
    let roots = src
        .iter()
        .map(|p| location(p))
        .collect::<Result<Vec<_>>>()?;
    let mut targets = HashSet::new();
    for (i, s) in roots.iter().enumerate() {
        if roots
            .iter()
            .enumerate()
            .any(|(j, t)| i != j && s.starts_with(t))
        {
            bail!("Overlapping selection")
        }
    }
    for p in dst {
        let t = location(p)?;
        ensure!(
            !roots.iter().any(|s| t.starts_with(s)) && targets.insert(t.clone()),
            "Self, descendant or overlapping destination"
        );
    }
    Ok(())
}
pub(super) fn check_leaf_overwrite(p: &Path, dir: bool, roots: &[PathBuf]) -> Result<()> {
    check(p, roots)?;
    let m = fs::symlink_metadata(p)?;
    ensure!(
        !dir && (m.is_file() || link(&m)),
        "Cannot merge directories or replace non-leaves"
    );
    Ok(())
}
pub(super) fn relative_subpath(rel: &OsStr) -> Result<PathBuf> {
    let p = Path::new(rel);
    ensure!(!rel.is_empty(), "Empty path");
    let mut out = PathBuf::new();
    for c in p {
        name(c)?;
        out.push(c);
        ensure!(!marker(&out), "Protected .git");
    }
    ensure!(out.as_os_str() == rel, "Non-normal path");
    Ok(out)
}
pub(super) fn parents(p: &Path) -> Result<()> {
    for a in p.ancestors().skip(1).filter(|a| !a.as_os_str().is_empty()) {
        ensure!(
            !marker(a) && !link(&fs::symlink_metadata(a)?),
            "Unsafe ancestor"
        );
    }
    Ok(())
}

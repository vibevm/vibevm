//! Backdate byte-identical tracked sources without touching directories.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
);
use super::*;
use crate::{config::SyncSourceMtime, git::GitCommandOutput};
use std::{collections::BTreeMap, io::Read};
use vibe_reflink::is_symlink_or_junction as link;

fn real_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir() && !link(&m))
}
fn regular(path: &Path) -> Option<fs::Metadata> {
    fs::symlink_metadata(path)
        .ok()
        .filter(|m| m.is_file() && !link(m))
}
fn has_real_local_cachedir_tag(target: &Path) -> bool {
    const SIG: &[u8] = b"Signature: 8a477f597d28d172789f06886806bc55";
    let tag = target.join("CACHEDIR.TAG");
    let mut buf = [0; SIG.len()];
    real_dir(target)
        && regular(&tag).is_some()
        && fs::File::open(tag)
            .and_then(|mut f| f.read_exact(&mut buf))
            .is_ok()
        && buf == SIG
}
fn git_error(out: &GitCommandOutput, args: &[&str]) -> WtError {
    WtError::Git {
        args: args.join(" "),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        code: out.status_code,
    }
}
fn checked(repo: &RepoContext, root: &Path, args: &[&str]) -> WtResult<Vec<u8>> {
    let out = repo.git(root, args)?;
    if !out.success {
        return Err(git_error(&out, args));
    }
    Ok(out.stdout)
}
fn dirty(repo: &RepoContext, root: &Path) -> WtResult<Option<BTreeSet<PathBuf>>> {
    let raw = checked(
        repo,
        root,
        &["--no-optional-locks", "status", "--porcelain", "-z", "-uno"],
    )?;
    let Ok(text) = std::str::from_utf8(&raw) else {
        return Ok(None);
    };
    let mut fields = text.split_terminator('\0');
    let mut paths = BTreeSet::new();
    while let Some(rec) = fields.next() {
        let Some(path) = rec.get(3..) else {
            return Ok(None);
        };
        paths.insert(PathBuf::from(path));
        if rec.as_bytes()[..2].iter().any(|b| matches!(b, b'R' | b'C')) {
            let Some(old) = fields.next() else {
                return Ok(None);
            };
            paths.insert(PathBuf::from(old));
        }
    }
    Ok(Some(paths))
}
fn blobs(repo: &RepoContext, root: &Path) -> WtResult<BTreeMap<PathBuf, String>> {
    let raw = checked(repo, root, &["--no-optional-locks", "ls-files", "-s", "-z"])?;
    Ok(raw
        .split(|b| *b == 0)
        .filter_map(|rec| {
            let (meta, path) = std::str::from_utf8(rec).ok()?.split_once('\t')?;
            let mut fields = meta.split_whitespace();
            let mode = fields.next()?;
            let oid = fields.next()?;
            (matches!(mode, "100644" | "100755") && fields.next()? == "0")
                .then(|| (PathBuf::from(path), oid.to_owned()))
        })
        .collect())
}
fn ancestors(root: &Path, rel: &Path) -> bool {
    let mut dir = root.to_owned();
    let mut parts = rel.components().peekable();
    while let Some(part) = parts.next() {
        let Component::Normal(name) = part else {
            return false;
        };
        dir.push(name);
        if parts.peek().is_some() && !real_dir(&dir) {
            return false;
        }
    }
    true
}
fn files_equal_streaming(src: &Path, dst: &Path) -> WtResult<bool> {
    let mut a = fs::File::open(src).map_err(|e| WtError::io(src, e))?;
    let mut b = fs::File::open(dst).map_err(|e| WtError::io(dst, e))?;
    let (mut x, mut y) = ([0; 8192], [0; 8192]);
    loop {
        let n = a.read(&mut x).map_err(|e| WtError::io(src, e))?;
        if n == 0 {
            return b
                .read(&mut y[..1])
                .map(|n| n == 0)
                .map_err(|e| WtError::io(dst, e));
        }
        b.read_exact(&mut y[..n]).map_err(|e| WtError::io(dst, e))?;
        if x[..n] != y[..n] {
            return Ok(false);
        }
    }
}
fn classify_refresh_output(out: &GitCommandOutput, dirty: bool) -> WtResult<()> {
    match out.status_code {
        Some(0) => Ok(()),
        Some(1) if dirty => Ok(()),
        _ => Err(git_error(out, &["update-index", "--refresh", "-q"])),
    }
}
/// Reuse earlier donor timestamps only after index, path and byte verification.
/// ```
/// use vibe_wt::{config::SyncSourceMtime,git::RepoContext,hydrate::sync_donor_source_mtimes};
/// let tmp=tempfile::tempdir().unwrap();
/// let p=tmp.path();
/// assert!(std::process::Command::new("git").arg("init").arg(p).status().unwrap().success());
/// let repo=RepoContext::discover(p).unwrap();
/// assert_eq!(sync_donor_source_mtimes(&repo,p,p,SyncSourceMtime::Enabled,false,None).unwrap(),0);
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn sync_donor_source_mtimes(
    repo: &RepoContext,
    donor_root: &Path,
    dest_root: &Path,
    policy: SyncSourceMtime,
    is_newly_created: bool,
    dirty_copied_files: Option<&BTreeSet<PathBuf>>,
) -> WtResult<usize> {
    if policy == SyncSourceMtime::Disabled
        || canonicalize_with_parents(donor_root) == canonicalize_with_parents(dest_root)
    {
        return Ok(0);
    }
    if policy == SyncSourceMtime::Auto
        && !(dest_root.join("Cargo.toml").is_file()
            && has_real_local_cachedir_tag(&dest_root.join("target")))
    {
        return Ok(0);
    }
    let Some(dest_dirty) = dirty(repo, dest_root)? else {
        return Ok(0);
    };
    if !is_newly_created && !dest_dirty.is_empty() {
        return Ok(0);
    }
    let Some(donor_dirty) = dirty(repo, donor_root)? else {
        return Ok(0);
    };
    let donor_blobs = blobs(repo, donor_root)?;
    let mut updated = 0;
    for (rel, oid) in blobs(repo, dest_root)? {
        let clean = donor_blobs.get(&rel) == Some(&oid)
            && !donor_dirty.contains(&rel)
            && !dest_dirty.contains(&rel);
        let copied = is_newly_created && dirty_copied_files.is_some_and(|set| set.contains(&rel));
        if !(clean || copied) || !ancestors(donor_root, &rel) || !ancestors(dest_root, &rel) {
            continue;
        }
        let src = donor_root.join(&rel);
        let dst = dest_root.join(&rel);
        let (Some(a), Some(b)) = (regular(&src), regular(&dst)) else {
            continue;
        };
        if a.len() > 16 * 1024 * 1024 || a.len() != b.len() {
            continue;
        }
        let t = a.modified().map_err(|e| WtError::io(&src, e))?;
        if t < b.modified().map_err(|e| WtError::io(&dst, e))? && files_equal_streaming(&src, &dst)?
        {
            fs::File::options()
                .write(true)
                .open(&dst)
                .and_then(|f| f.set_modified(t))
                .map_err(|e| WtError::io(&dst, e))?;
            updated += 1;
        }
    }
    // DirtyCopy uses read-tree and preserves mtimes during installation. Its
    // index still needs stat data even when no further backdating was needed.
    if updated > 0 || (is_newly_created && dirty_copied_files.is_some()) {
        let out = repo.git(dest_root, &["update-index", "--refresh", "-q"])?;
        classify_refresh_output(&out, !dest_dirty.is_empty())?;
    }
    Ok(updated)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refresh_requires_success_or_known_dirty_exit() {
        for (code, dirty, ok) in [
            (Some(0), false, true),
            (Some(1), true, true),
            (Some(1), false, false),
            (None, true, false),
            (Some(128), true, false),
        ] {
            let out = GitCommandOutput {
                status_code: code,
                success: code == Some(0),
                stdout: vec![],
                stderr: vec![],
            };
            assert_eq!(classify_refresh_output(&out, dirty).is_ok(), ok);
        }
    }
}

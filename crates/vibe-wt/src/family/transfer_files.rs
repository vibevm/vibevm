//! No-follow materialization from the parent's working files, not its blobs.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
use super::invalid;
use crate::{WtError, WtResult, git::run_git};
use std::{
    collections::BTreeSet,
    fs, io,
    path::{Component, Path, PathBuf},
};
use vibe_reflink::{CapabilityCache, LinkMode, LinkOptions, is_symlink_or_junction, link_file};

pub(super) fn relative(raw: &str) -> WtResult<PathBuf> {
    let p = Path::new(raw);
    if p.as_os_str().is_empty()
        || p.components()
            .any(|c| !matches!(c,Component::Normal(s) if !s.eq_ignore_ascii_case(".git")))
        || p.components()
            .next()
            .is_some_and(|c| c.as_os_str().eq_ignore_ascii_case(".env.vwt"))
    {
        return Err(invalid(format!(
            "reserved or invalid path {raw:?}; use --no-stash"
        )));
    }
    Ok(p.into())
}
fn metadata(p: &Path) -> WtResult<Option<fs::Metadata>> {
    match fs::symlink_metadata(p) {
        Ok(m) => Ok(Some(m)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(WtError::io(p, e)),
    }
}
fn parents(root: &Path, rel: &Path) -> WtResult<()> {
    let mut p = root.to_owned();
    for c in rel.parent().into_iter().flat_map(Path::components) {
        p.push(c);
        if let Some(m) = metadata(&p)?
            && (is_symlink_or_junction(&m) || !m.is_dir())
        {
            return Err(invalid(format!(
                "non-directory or symlink ancestor {}; use --no-stash",
                p.display()
            )));
        }
    }
    Ok(())
}
// Check the target one component at a time; even internal-looking payloads can
// traverse an intermediate symlink before a '..'. Do not resolve through links.
fn safe_payload(root: &Path, rel: &Path) -> WtResult<()> {
    let src = root.join(rel);
    let payload = fs::read_link(&src).map_err(|e| WtError::io(&src, e))?;
    let mut path = rel.parent().unwrap_or(Path::new("")).to_owned();
    for c in payload.components() {
        match c {
            Component::Normal(n) if !n.eq_ignore_ascii_case(".git") => {
                path.push(n);
                if metadata(&root.join(&path))?.is_some_and(|m| is_symlink_or_junction(&m)) {
                    return Err(invalid("chained symlink; use --no-stash"));
                }
            }
            Component::CurDir => (),
            Component::ParentDir if path.pop() => (),
            _ => {
                return Err(invalid(format!(
                    "escaping symlink {}; use --no-stash",
                    rel.display()
                )));
            }
        }
    }
    Ok(())
}
pub(super) fn copy(
    parent: &Path,
    child: &Path,
    rel: &Path,
    tracked: bool,
    cache: &CapabilityCache,
) -> WtResult<()> {
    parents(parent, rel)?;
    parents(child, rel)?;
    let src = parent.join(rel);
    let dst = child.join(rel);
    let Some(m) = metadata(&src)? else {
        return if tracked {
            Ok(())
        } else {
            Err(invalid("untracked source vanished during transfer"))
        };
    };
    if is_symlink_or_junction(&m) {
        safe_payload(parent, rel)?;
    } else if m.is_dir() && tracked {
        return Ok(());
    } else if !m.is_file() {
        return Err(invalid(format!(
            "special file or embedded repository {}; use --no-stash",
            rel.display()
        )));
    }
    link_file(
        &src,
        &dst,
        LinkOptions::with_link_mode(LinkMode::Auto).with_force_overwrite(false),
        cache,
    )?;
    if m.is_file() {
        fs::set_permissions(&dst, m.permissions()).map_err(|e| WtError::io(&dst, e))?;
    }
    Ok(())
}
pub(super) fn empty_gitlink(parent: &Path, child: &Path, rel: &Path) -> WtResult<()> {
    parents(parent, rel)?;
    parents(child, rel)?;
    if let Some(m) = metadata(&parent.join(rel))? {
        if is_symlink_or_junction(&m) || !m.is_dir() {
            return Err(invalid("gitlink changed on disk; use --no-stash"));
        }
        fs::create_dir_all(child.join(rel)).map_err(|e| WtError::io(child.join(rel), e))?;
    }
    Ok(())
}
// ls-files intentionally omits sockets/FIFOs, so its successful enumeration is
// not proof that the non-ignored working tree consists only of transferable files.
pub(super) fn check_unlisted(root: &Path, index: &Path, links: &BTreeSet<PathBuf>) -> WtResult<()> {
    let mut dirs = vec![PathBuf::new()];
    while let Some(dir) = dirs.pop() {
        let abs = root.join(&dir);
        for entry in fs::read_dir(&abs).map_err(|e| WtError::io(&abs, e))? {
            let entry = entry.map_err(|e| WtError::io(&abs, e))?;
            let p = dir.join(entry.file_name());
            if p == Path::new(".git") || links.contains(&p) {
                continue;
            }
            if entry.file_name().eq_ignore_ascii_case(".git") {
                return Err(invalid("embedded .git; use --no-stash"));
            }
            let m = fs::symlink_metadata(entry.path()).map_err(|e| WtError::io(entry.path(), e))?;
            if m.is_file() || is_symlink_or_junction(&m) {
                continue;
            }
            let path = p
                .to_str()
                .ok_or_else(|| invalid("non-UTF-8 path; use --no-stash"))?;
            let ignored = run_git(
                root,
                &[
                    "--no-optional-locks",
                    "-c",
                    "core.fsmonitor=false",
                    "check-ignore",
                    "-q",
                    "--",
                    path,
                ],
                &[("GIT_INDEX_FILE", index.as_os_str())],
                None,
            )?;
            match ignored.status_code {
                Some(0) => continue,
                Some(1) => (),
                _ => return Err(invalid("could not determine ignore state")),
            }
            if m.is_dir() {
                dirs.push(p);
            } else {
                return Err(invalid(format!("special file {path}; use --no-stash")));
            }
        }
    }
    Ok(())
}

//! Symlink-escape guard and cross-platform path normalization helpers.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS");

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use crate::LinkError;

/// Maximum symlink indirection depth allowed while resolving a candidate path.
const MAX_SYMLINK_HOPS: usize = 40;

/// Verify that `candidate` resolves within `root` without escaping via `..`
/// segments or intermediate/dangling symlinks.
///
/// Returns the normalized canonical path of `candidate` when it is safely
/// contained within `root`, or [`LinkError::PathEscape`] if it escapes.
///
/// ```
/// use vibe_reflink::ensure_path_within_root;
///
/// let dir = tempfile::tempdir().unwrap();
/// let inside = dir.path().join("sub/file.txt");
/// assert!(ensure_path_within_root(dir.path(), &inside).is_ok());
///
/// let outside = dir.path().join("../escape.txt");
/// assert!(ensure_path_within_root(dir.path(), &outside).is_err());
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS"
)]
pub fn ensure_path_within_root(root: &Path, candidate: &Path) -> Result<PathBuf, LinkError> {
    let abs_root = absolutize(root)?;
    let abs_candidate = if candidate.is_relative() {
        abs_root.join(candidate)
    } else {
        candidate.to_path_buf()
    };

    let canon_root = resolve_following_symlinks(&abs_root, MAX_SYMLINK_HOPS)?;
    let canon_candidate = resolve_following_symlinks(&abs_candidate, MAX_SYMLINK_HOPS)?;

    if canon_candidate.starts_with(&canon_root) {
        Ok(canon_candidate)
    } else {
        Err(LinkError::PathEscape {
            root: root.to_path_buf(),
            target: candidate.to_path_buf(),
        })
    }
}

/// Convert a possibly-relative path into an absolute path without calling `std::env`.
pub(crate) fn absolutize(path: &Path) -> Result<PathBuf, LinkError> {
    if path.is_absolute() {
        return Ok(strip_windows_verbatim(path));
    }
    let cwd = fs::canonicalize(Path::new(".")).map_err(|err| LinkError::io(path, err))?;
    Ok(strip_windows_verbatim(&cwd.join(path)))
}

/// Resolve `path` component-by-component, expanding existing and dangling
/// symlinks while keeping non-existent tail segments normalized.
fn resolve_following_symlinks(path: &Path, hops_left: usize) -> Result<PathBuf, LinkError> {
    if hops_left == 0 {
        return Err(LinkError::io(
            path,
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "too many levels of symbolic links",
            ),
        ));
    }

    let cleaned = strip_windows_verbatim(path);
    let mut resolved = PathBuf::new();

    for comp in cleaned.components() {
        match comp {
            Component::Prefix(prefix) => resolved.push(prefix.as_os_str()),
            Component::RootDir => resolved.push(comp.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                // Only pop normal components; never pop past root/prefix.
                if matches!(
                    resolved.components().next_back(),
                    Some(Component::Normal(_))
                ) {
                    resolved.pop();
                }
            }
            Component::Normal(seg) => {
                resolved.push(seg);
                match fs::symlink_metadata(&resolved) {
                    Ok(meta) if crate::is_symlink_or_junction(&meta) => {
                        let link_target = fs::read_link(&resolved)
                            .map_err(|err| LinkError::io(&resolved, err))?;
                        let next_base = if link_target.is_absolute() {
                            link_target
                        } else if let Some(parent) = resolved.parent() {
                            parent.join(link_target)
                        } else {
                            link_target
                        };
                        resolved = resolve_following_symlinks(&next_base, hops_left - 1)?;
                    }
                    Ok(_) => {}
                    Err(err) if err.kind() == io::ErrorKind::NotFound => {}
                    Err(err) => return Err(LinkError::io(&resolved, err)),
                }
            }
        }
    }

    Ok(strip_windows_verbatim(&resolved))
}

/// Strip Windows `\\?\` / `\??\` verbatim disk prefixes so `Path::starts_with`
/// matches cleanly against ordinary drive-letter roots.
pub(crate) fn strip_windows_verbatim(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    for prefix in [r"\\?\", r"\??\"] {
        if let Some(rest) = text.strip_prefix(prefix)
            && !rest.starts_with("UNC\\")
        {
            return PathBuf::from(rest);
        }
    }
    path.to_path_buf()
}

/// Normalize overlapping inputs before mutating either tree.
pub(crate) fn check_disjoint(src: &Path, dst: &Path) -> Result<(), LinkError> {
    let src = resolve_following_symlinks(&absolutize(src)?, MAX_SYMLINK_HOPS)?;
    let dst = resolve_following_symlinks(&absolutize(dst)?, MAX_SYMLINK_HOPS)?;
    if dst.starts_with(&src) || src.starts_with(&dst) {
        return Err(LinkError::InvalidTarget {
            path: dst,
            reason: "source and destination trees must be disjoint".to_owned(),
        });
    }
    Ok(())
}

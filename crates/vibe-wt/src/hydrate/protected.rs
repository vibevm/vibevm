//! Expand hydration candidates without allowing a whole-tree operation to cover protected files.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
use super::*;

/// File and deletion paths owned by child checkout, relative to its root.
/// ```
/// let paths = vibe_wt::hydrate::ProtectionManifest::default();
/// assert!(paths.is_empty());
/// ```
pub type ProtectionManifest = BTreeSet<PathBuf>;

/// Whether a write to a file or entire subtree intersects the checkout.
/// ```
/// use std::path::{Path,PathBuf};
/// use vibe_wt::hydrate::{ProtectionManifest, collides};
/// let p=ProtectionManifest::from([PathBuf::from("src/a")]);
/// assert!(collides(&p,Path::new("src")));
/// ```
pub fn collides(paths: &ProtectionManifest, p: &Path) -> bool {
    covered(paths, p)
        || paths
            .range(p.to_owned()..)
            .next()
            .is_some_and(|x| x.starts_with(p))
}
fn covered(paths: &ProtectionManifest, p: &Path) -> bool {
    p.ancestors().any(|q| paths.contains(q))
}

pub(super) fn candidates(
    repo: &RepoContext,
    src: &Path,
    dst: &Path,
    items: BTreeSet<PathBuf>,
    paths: &ProtectionManifest,
    nested: &[PathBuf],
) -> WtResult<BTreeSet<PathBuf>> {
    if paths.is_empty() {
        return Ok(items);
    }
    let mut out = BTreeSet::new();
    let mut queue: Vec<_> = items.into_iter().collect();
    while let Some(p) = queue.pop() {
        if covered(paths, &p) || is_excluded_rel_path(&p, src, nested) {
            continue;
        }
        for root in [src, dst] {
            for a in p.ancestors().skip(1) {
                let abs = root.join(a);
                if fs::symlink_metadata(&abs)
                    .is_ok_and(|m| vibe_reflink::is_symlink_or_junction(&m))
                {
                    return Err(WtError::InvalidInput {
                        field: "hydration".into(),
                        reason: format!("symlink ancestor {}", abs.display()),
                    });
                }
            }
        }
        let abs = src.join(&p);
        let m = fs::symlink_metadata(&abs).map_err(|e| WtError::io(&abs, e))?;
        let ignored = repo.git(
            src,
            &[
                "--no-optional-locks",
                "check-ignore",
                "--quiet",
                "--",
                p.to_str().ok_or_else(|| WtError::InvalidInput {
                    field: "hydration".into(),
                    reason: "non-UTF-8 path".into(),
                })?,
            ],
        )?;
        if !matches!(ignored.status_code, Some(0 | 1)) {
            return Err(WtError::Git {
                args: "check-ignore".into(),
                stderr: String::from_utf8_lossy(&ignored.stderr).into(),
                code: ignored.status_code,
            });
        }
        if m.is_dir()
            && !vibe_reflink::is_symlink_or_junction(&m)
            && (collides(paths, &p) || !ignored.success)
        {
            for e in fs::read_dir(&abs).map_err(|e| WtError::io(&abs, e))? {
                queue.push(p.join(e.map_err(|e| WtError::io(&abs, e))?.file_name()));
            }
        } else if ignored.success && !collides(paths, &p) {
            out.insert(p);
        }
    }
    Ok(out)
}
pub(super) struct LiveCopy {
    #[cfg(feature = "tui")]
    bar: Option<indicatif::ProgressBar>,
}
impl LiveCopy {
    pub(super) fn new(policy: DisplayPolicy) -> Self {
        #[cfg(not(feature = "tui"))]
        let _ = policy;
        Self {
            #[cfg(feature = "tui")]
            bar: policy
                .allows_prompt()
                .then(indicatif::ProgressBar::new_spinner),
        }
    }
}
impl ProgressSink for LiveCopy {
    fn update(&self, p: CopyProgress) {
        #[cfg(not(feature = "tui"))]
        let _ = p;
        #[cfg(feature = "tui")]
        if let Some(b) = &self.bar {
            b.set_message(format!("reflink {} · hardlink {} · copied {} ({} bytes written) · {} known logical bytes · {} opaque trees", p.reflinked_files, p.hardlinked_files, p.copied_files, p.copied_bytes_written, p.logical_bytes_done, p.cloned_trees));
            b.tick();
        }
    }
}
impl Drop for LiveCopy {
    fn drop(&mut self) {
        #[cfg(feature = "tui")]
        if let Some(b) = &self.bar {
            b.finish_and_clear();
        }
    }
}

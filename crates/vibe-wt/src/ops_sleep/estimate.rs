#![deny(unsafe_code)]
use crate::{
    WtError, WtResult,
    git::{
        RepoContext, audit::without_preview_writes as preview, canonicalize_with_parents as canon,
    },
    ops_trash,
};
use std::{
    collections::BTreeSet as Set,
    fs,
    path::{Path, PathBuf},
};

pub(super) fn estimate(root: &Path, dirs: Vec<PathBuf>) -> WtResult<u64> {
    #[cfg(unix)]
    let mut seen = Set::new();
    let mut total = 0u64;
    for dir in dirs {
        let p = root.join(dir);
        for entry in walkdir::WalkDir::new(&p).follow_root_links(false) {
            let entry = entry.map_err(|e| WtError::io(&p, e.into()))?;
            let m = fs::symlink_metadata(entry.path()).map_err(|e| WtError::io(entry.path(), e))?;
            if !m.is_file() || vibe_reflink::is_symlink_or_junction(&m) {
                continue;
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                if !seen.insert((m.dev(), m.ino())) {
                    continue;
                }
            }
            total = total.saturating_add(m.len());
        }
    }
    Ok(total)
}

pub(crate) fn estimate_awake_sleep_reclaimable_bytes_readonly(
    repo: &RepoContext,
    path: &Path,
    explicit: &[String],
) -> WtResult<u64> {
    preview(|| {
        let root = canon(path);
        if crate::git::worktree_has_active_clean_filter(&root)? {
            return Ok(0);
        }
        let plan = ops_trash::inspect_worktree_before_trash(repo, &root, explicit)?;
        estimate(&root, plan.planned_evictable_dirs())
    })
}

/// Estimate confirmed directory bytes without refreshing Git's index.
/// ```
/// let _ = vibe_wt::ops_sleep::estimate_sleep_reclaimable_bytes_readonly;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn estimate_sleep_reclaimable_bytes_readonly(
    repo: &RepoContext,
    path: &Path,
    explicit: &[String],
) -> WtResult<u64> {
    preview(|| {
        let root = canon(path);
        if super::inspect_sleep_readonly(&repo.git_common_dir, &root)?.is_some() {
            return Ok(0);
        }
        estimate_awake_sleep_reclaimable_bytes_readonly(repo, &root, explicit)
    })
}

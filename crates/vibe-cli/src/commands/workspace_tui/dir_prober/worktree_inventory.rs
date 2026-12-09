//! Live Git inventory and the listing-scoped family document it was joined with.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES");
use super::phase_a;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use vibe_wt::{RepoContext, family::FamilyDocument};

#[derive(Debug)]
pub(crate) struct WorktreeSnapshotRow {
    pub path: PathBuf,
    pub branch: Option<String>,
    pub head: Option<String>,
    pub is_detached: bool,
    pub is_locked: bool,
    pub is_primary: bool,
}

#[derive(Debug)]
pub(crate) struct WorktreeInventorySnapshot {
    pub common_dir: PathBuf,
    pub rows: Vec<WorktreeSnapshotRow>,
    pub family: Option<Arc<FamilyDocument>>,
    pub family_error: Option<String>,
}

impl WorktreeInventorySnapshot {
    pub(super) fn load(root: &Path, snapshot: &mut phase_a::Snapshot) -> anyhow::Result<Self> {
        let repo = RepoContext::discover(root)?;
        let common_dir = repo.git_common_dir.canonicalize()?;
        let rows = repo
            .list_worktrees()?
            .into_iter()
            .filter(|w| !w.is_bare && !w.is_prunable)
            .map(|w| {
                let is_primary = phase_a::plain_dir(&w.path.join(".git"))
                    && w.path
                        .join(".git")
                        .canonicalize()
                        .is_ok_and(|p| p == common_dir);
                WorktreeSnapshotRow {
                    path: w.path,
                    branch: w.branch,
                    // Git porcelain represents an unborn branch with a null object id.
                    head: w.head.filter(|oid| !oid.bytes().all(|b| b == b'0')),
                    is_detached: w.is_detached,
                    is_locked: w.is_locked,
                    is_primary,
                }
            })
            .collect();
        let (family, family_error) = match snapshot.family(&common_dir) {
            Ok(doc) => (Some(Arc::clone(doc)), None),
            Err(message) => (None, Some((*message).to_owned())),
        };
        Ok(Self {
            common_dir,
            rows,
            family,
            family_error,
        })
    }
}

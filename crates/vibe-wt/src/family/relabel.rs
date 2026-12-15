//! Relabel a physical place without moving its checkout or renaming its branch.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::{FamilyStore, ensure_initialized, invalid, reconcile, set_place_label};
use crate::{RepoContext, WtResult, canonicalize_with_parents, resolve_worktree_selector};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The stable place and the label change that was committed.
/// ```
/// let _: Option<vibe_wt::PlaceRelabelReport> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaceRelabelReport {
    pub place_id: String,
    pub previous_label: String,
    pub new_label: String,
    pub worktree_path: PathBuf,
}

/// Validate before discovery, then change only the selected place's label.
/// ```
/// assert!(vibe_wt::run_place_relabel(std::path::Path::new("."), None, "\tbad").is_err());
/// ```
pub fn run_place_relabel(
    cwd: &Path,
    selector: Option<&str>,
    new_label: &str,
) -> WtResult<PlaceRelabelReport> {
    if new_label.chars().any(char::is_control) || new_label.trim().is_empty() {
        return Err(invalid(
            "place label cannot be empty or contain control characters",
        ));
    }
    let repo = RepoContext::discover(cwd)?;
    let wt = resolve_worktree_selector(&repo, cwd, selector)?;
    let path = canonicalize_with_parents(&wt.path);
    ensure_initialized(&repo.git_common_dir)?;
    let store = FamilyStore::new(&repo.git_common_dir);
    let doc = reconcile(&store)?;
    let place = doc
        .places
        .values()
        .find(|p| canonicalize_with_parents(Path::new(&p.path)) == path)
        .ok_or_else(|| invalid("selected checkout has no place"))?;
    let updated = set_place_label(&store, &place.id, new_label.trim())?;
    Ok(PlaceRelabelReport {
        place_id: updated.id,
        previous_label: place.label.clone(),
        new_label: updated.label,
        worktree_path: path,
    })
}

//! Read-only eligibility for reversible place removal; never permission to purge.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::gates;
use crate::{
    CliConfigOverrides, RepoContext, ResolvedConfig, WtEnv, WtError, WtResult, family, git,
};
use std::path::Path;

/// An observation, not a waiver of removal's commit-time gates or purge modal.
/// Unmerged branches remain protected by ordinary removal without `-D`.
/// ```
/// assert!(vibe_wt::CleanLeafVerdict::CleanLeaf.is_clean_leaf());
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CleanLeafVerdict {
    CleanLeaf,
    RequiresConfirmation { reasons: Vec<String> },
}
impl CleanLeafVerdict {
    /// Whether this snapshot has no disqualifying reasons.
    /// ```
    /// let v = vibe_wt::CleanLeafVerdict::RequiresConfirmation { reasons: vec!["dirty".into()] };
    /// assert!(!v.is_clean_leaf());
    /// ```
    pub fn is_clean_leaf(&self) -> bool {
        matches!(self, Self::CleanLeaf)
    }
}

/// Inspect all eligibility reasons offline without publishing metadata.
/// ```
/// let _ = vibe_wt::classify_clean_leaf_place;
/// ```
pub fn classify_clean_leaf_place(
    cwd: &Path,
    env: &WtEnv,
    target: Option<&str>,
) -> WtResult<CleanLeafVerdict> {
    git::audit::without_preview_writes(|| {
        let offline = WtEnv {
            offline: true,
            ..env.clone()
        };
        let repo = RepoContext::discover(cwd)?;
        let wt = crate::resolve_worktree_selector(&repo, cwd, target)?;
        let path = git::canonicalize_with_parents(&wt.path);
        let mut reasons = Vec::new();
        let primary = gates::is_main_worktree(&repo, &path);
        if primary {
            reasons.push("primary worktree".into());
        }
        let mut locked = wt.is_locked;
        if !primary {
            match gates::verify_ownership_backlink(&repo, &path) {
                Ok(admin) => locked |= gates::is_locked_on_disk(&admin.wt_admin_dir),
                Err(e) => reasons.push(format!("uncertain worktree metadata: {e}")),
            }
        }
        if locked {
            reasons.push("locked worktree".into());
        }
        match family::overlay_live_inventory(&family::FamilyStore::new(&repo.git_common_dir)) {
            Ok(doc) => {
                if !doc.pending.is_empty() {
                    reasons.push("pending family operation".into());
                }
                match doc.places.values().find(|p| Path::new(&p.path) == path) {
                    Some(p) => {
                        if doc
                            .places
                            .values()
                            .any(|c| c.parent_place.as_deref() == Some(&p.id))
                            || doc
                                .nodes
                                .values()
                                .any(|c| c.parent_id.as_deref() == Some(&p.id))
                        {
                            reasons.push("living child places".into());
                        }
                    }
                    None => reasons.push("uncertain place identity".into()),
                }
            }
            Err(e) => reasons.push(format!("uncertain family metadata: {e}")),
        }
        match git::worktree_has_active_clean_filter(&path) {
            Ok(true) => reasons.push("dirty state unknown: external Git filter".into()),
            Ok(false) => match gates::dirty_files_porcelain_z(&repo, &path) {
                Ok(files) if !files.is_empty() => reasons.push("dirty or untracked files".into()),
                Ok(_) => (),
                Err(e) => reasons.push(format!("uncertain dirty state: {e}")),
            },
            Err(e) => reasons.push(format!("uncertain filter metadata: {e}")),
        }
        match crate::lease::ensure_unleased_strict_readonly(
            &repo.git_common_dir,
            &path,
            "active agent lease",
        ) {
            Ok(()) => (),
            Err(WtError::WorktreeLeased { .. }) => reasons.push("active agent lease".into()),
            Err(e) => return Err(e),
        }
        if wt.is_detached {
            match wt.head.as_deref() {
                Some(head) => match repo.git_checked(
                    &path,
                    &[
                        "for-each-ref",
                        "--format=%(refname)",
                        &format!("--contains={head}"),
                    ],
                ) {
                    Ok(refs) if refs.is_empty() => {
                        reasons.push("unreferenced detached HEAD commits".into())
                    }
                    Ok(_) => (),
                    Err(e) => reasons.push(format!("uncertain detached HEAD references: {e}")),
                },
                None => reasons.push("uncertain detached HEAD".into()),
            }
        }
        match ResolvedConfig::load(&repo, Some(&path), &offline, &CliConfigOverrides::default()) {
            Ok(cfg) if !cfg.resources.is_empty() => reasons.push("declared resources".into()),
            Ok(_) => (),
            Err(e) => reasons.push(format!("uncertain resource configuration: {e}")),
        }
        Ok(if reasons.is_empty() {
            CleanLeafVerdict::CleanLeaf
        } else {
            CleanLeafVerdict::RequiresConfirmation { reasons }
        })
    })
}

#![deny(unsafe_code)]
//! Reversible pruning of integrated, unoccupied local branches.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use crate::git::integration::{IntegrationReason, check_branch_integration};
use crate::{
    RepoContext, WtEnv, WtResult,
    family::{self, BranchHome, FamilyStore},
};
use serde::{Deserialize, Serialize};
use std::{
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

/// Controls branch pruning independently from worktree pruning.
/// ```
/// assert!(!vibe_wt::PruneBranchesOptions::default().dry_run);
/// ```
#[derive(Debug, Clone)]
pub struct PruneBranchesOptions {
    pub dry_run: bool,
    pub min_age_secs: u64,
}
impl Default for PruneBranchesOptions {
    fn default() -> Self {
        Self {
            dry_run: false,
            min_age_secs: super::DEFAULT_PRUNE_MIN_AGE_SECS,
        }
    }
}
/// An integrated branch and its reversible deletion receipt.
/// ```
/// let _ = std::any::type_name::<vibe_wt::PrunedBranchEntry>();
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrunedBranchEntry {
    pub branch: String,
    pub full_ref: String,
    pub target: String,
    pub integration: IntegrationReason,
    pub removed: bool,
    pub backup_ref: Option<String>,
    pub undo_id: Option<String>,
}
/// A retained local branch and its safety gate.
/// ```
/// let _ = std::any::type_name::<vibe_wt::PruneBranchSkipped>();
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PruneBranchSkipped {
    pub branch: String,
    pub reason: String,
}
/// Summary of branch pruning or its zero-write preview.
/// ```
/// assert!(vibe_wt::PruneBranchesReport::default().pruned.is_empty());
/// ```
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct PruneBranchesReport {
    pub dry_run: bool,
    pub pruned: Vec<PrunedBranchEntry>,
    pub skipped: Vec<PruneBranchSkipped>,
}
/// Prune integrated branches with backup refs and journal-backed undo.
/// ```
/// let _ = vibe_wt::run_prune_branches;
/// ```
pub fn run_prune_branches(
    cwd: &Path,
    env: &WtEnv,
    opts: &PruneBranchesOptions,
) -> WtResult<PruneBranchesReport> {
    if opts.dry_run {
        crate::git::audit::without_preview_writes(|| prune(cwd, env, opts))
    } else {
        prune(cwd, env, opts)
    }
}
fn short(name: &str) -> &str {
    name.strip_prefix("refs/heads/").unwrap_or(name)
}
fn prune(cwd: &Path, env: &WtEnv, opts: &PruneBranchesOptions) -> WtResult<PruneBranchesReport> {
    let repo = RepoContext::discover(cwd)?;
    let store = FamilyStore::new(&repo.git_common_dir);
    let configured = store.read()?;
    let doc = if opts.dry_run {
        family::overlay_live_inventory(&store)?
    } else {
        family::reconcile(&store)?
    };
    let default = repo.default_branch_with_offline(env.offline)?.branch;
    let mut branches: Vec<_> = doc
        .branches
        .values()
        .filter(|b| b.full_ref.starts_with("refs/heads/"))
        .collect();
    branches.sort_by(|a, b| a.name.cmp(&b.name));
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let mut report = PruneBranchesReport {
        dry_run: opts.dry_run,
        ..Default::default()
    };
    for b in &branches {
        let configured_target = configured
            .branches
            .get(&b.full_ref)
            .and_then(|b| b.merge_target.as_deref())
            .or(b.merge_target.as_deref());
        let target = configured_target.map(short).unwrap_or(&default);
        let reason = if b.name == default {
            Some("default branch")
        } else if matches!(b.home, BranchHome::Active { .. }) {
            Some("active in worktree")
        } else if b.shelf_id.is_some() {
            Some("has shelved uncommitted work")
        } else if branches.iter().any(|child| {
            child.full_ref != b.full_ref
                && child.logical_parent.as_deref().map(short) == Some(b.name.as_str())
        }) {
            Some("has child branches")
        } else if opts.min_age_secs > 0 && {
            let epoch = repo.git_checked(
                &repo.git_common_dir,
                &["show", "-s", "--format=%ct", &b.full_ref],
            )?;
            epoch
                .trim()
                .parse::<u64>()
                .map_or(true, |epoch| now.saturating_sub(epoch) < opts.min_age_secs)
        } {
            Some("younger than min-age")
        } else if configured_target.is_some()
            && (!branches.iter().any(|t| t.name == target)
                || !repo
                    .git(
                        &repo.git_common_dir,
                        &["show-ref", "--verify", &format!("refs/heads/{target}")],
                    )?
                    .success)
        {
            Some("stale merge target")
        } else {
            None
        };
        if let Some(reason) = reason {
            report.skipped.push(PruneBranchSkipped {
                branch: b.name.clone(),
                reason: reason.into(),
            });
            continue;
        }
        let proof = check_branch_integration(&repo, &b.name, target)?;
        let Some(integration) = proof.reason.filter(|_| proof.commits_reachable()) else {
            report.skipped.push(PruneBranchSkipped {
                branch: b.name.clone(),
                reason: format!("not integrated into `{target}`"),
            });
            continue;
        };
        let receipt = if opts.dry_run {
            None
        } else {
            Some(crate::ops_branch::run_branch_delete(
                cwd, env, &b.name, false, false,
            )?)
        };
        report.pruned.push(PrunedBranchEntry {
            branch: b.name.clone(),
            full_ref: b.full_ref.clone(),
            target: target.into(),
            integration,
            removed: receipt.is_some(),
            backup_ref: receipt.as_ref().and_then(|r| r.backup_ref.clone()),
            undo_id: receipt.and_then(|r| r.undo_id),
        });
    }
    Ok(report)
}

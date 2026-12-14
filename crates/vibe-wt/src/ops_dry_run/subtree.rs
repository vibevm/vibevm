#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
);
use super::*;
/// Planned actions for one checkout, in leaves-first execution order.
/// ```
/// let _ = std::mem::size_of::<vibe_wt::ops_dry_run::RemoveDryRunNode>();
/// ```
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct RemoveDryRunNode {
    #[serde(default)]
    pub planned_resources: Vec<crate::hooks::resources::PlannedResourceCommand>,
    #[serde(default)]
    pub node_id: Option<String>,
    #[serde(default)]
    pub parent_id: Option<String>,
    pub depth: usize,
    pub worktree_path: PathBuf,
    pub branch: Option<String>,
    pub target_branch: String,
    pub would_delete_branch: bool,
    #[serde(default)]
    pub unmerged_branch: Option<UnmergedBranchNotice>,
    pub would_create_backup_ref: Option<String>,
    pub reclaimed_slot: Option<u32>,
    pub would_purge_immediately: bool,
    #[serde(default)]
    pub retain_until_epoch_secs: Option<u64>,
    #[serde(default)]
    pub preserved_outside_git: Vec<String>,
    #[serde(default)]
    pub force_delete: bool,
}
pub(super) fn nodes(
    repo: &RepoContext,
    env: &WtEnv,
    plan: &family::remove_plan::Plan,
    cfg: &ResolvedConfig,
    opts: &RemoveOptions,
    deadline: Option<u64>,
) -> WtResult<Vec<RemoveDryRunNode>> {
    let slots = SlotAllocator::new(&repo.git_common_dir, &repo.repo_name, cfg.port_stride)
        .list_unlocked()?;
    plan.items
        .iter()
        .zip(&plan.removing_paths)
        .map(|(item, path)| {
            let cfg = ResolvedConfig::load(repo, Some(path), env, &CliConfigOverrides::default())?;
            let preserved_outside_git = if deadline.is_some() && !item.filtered {
                crate::ops_trash::inspect_worktree_before_trash(
                    repo,
                    path,
                    &cfg.hydrate_cache_paths,
                )?
                .planned_preserved_outside_git()
                .to_vec()
            } else {
                vec![]
            };
            let branch = item.wt.branch.clone();
            let would_create_backup_ref = item
                .backup
                .then(|| preview_unified_backup_ref_name(branch.as_deref().unwrap_or("detached")));
            Ok(RemoveDryRunNode {
                planned_resources: crate::ops_switch::resources::preview(
                    repo,
                    &cfg,
                    path,
                    branch.as_deref().unwrap_or("detached"),
                    &item.effective_target,
                    slots.iter().find(|r| r.path == *path).map(|r| r.slot),
                    true,
                )?,
                node_id: Some(item.node.id.clone()),
                parent_id: item.node.parent_id.clone(),
                depth: item.depth,
                worktree_path: path.clone(),
                branch,
                target_branch: item.effective_target.clone(),
                would_delete_branch: !opts.keep_branch
                    && item
                        .integration_check
                        .as_ref()
                        .is_some_and(|p| opts.force_delete || p.is_integrated()),
                unmerged_branch: item.notice(repo, opts)?,
                would_create_backup_ref,
                reclaimed_slot: slots.iter().find(|r| r.path == *path).map(|r| r.slot),
                would_purge_immediately: deadline.is_none(),
                retain_until_epoch_secs: deadline,
                preserved_outside_git,
                force_delete: opts.force_delete,
            })
        })
        .collect()
}

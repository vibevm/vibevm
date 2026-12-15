specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::*;
#[path = "subtree.rs"]
mod subtree;
use crate::ops_remove::unmerged::*;
pub use subtree::RemoveDryRunNode;
fn ensure_unleased(repo: &RepoContext, path: &Path) -> WtResult<()> {
    crate::lease::ensure_unleased_strict_readonly(
        &repo.git_common_dir,
        path,
        "wait for the active agent to exit",
    )
}

use crate::{
    family::{self, transfer::isolated_git},
    lock_guard::*,
    ops_merge::*,
    ops_remove::{self, gates::*},
};
/// Read-only remove plan.
/// ```
/// use vibe_wt::ops_dry_run::RemoveDryRunReport;
/// ```
#[derive(Debug, serde::Serialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct RemoveDryRunReport {
    #[serde(default)]
    pub planned_resources: Vec<crate::hooks::resources::PlannedResourceCommand>,
    #[serde(default)]
    pub recursive: bool,
    #[serde(default)]
    pub reparent: bool,
    #[serde(default)]
    pub nodes: Vec<RemoveDryRunNode>,
    #[serde(default)]
    pub reparent_rehydrated: Vec<String>,
    #[serde(default)]
    pub reparent_missing: Vec<ReparentMissingNotice>,
    #[serde(default)]
    pub retain_until_epoch_secs: Option<u64>,
    #[serde(default)]
    pub preserved_outside_git: Vec<String>,
    #[serde(default)]
    pub would_purge_immediately: bool,
    #[serde(default)]
    pub unmerged_branch: Option<crate::ops_remove::UnmergedBranchNotice>,
    pub worktree_path: PathBuf,
    pub planned_worktrees: Vec<PathBuf>,
    pub branch: Option<String>,
    pub would_delete_branch: bool,
    pub would_create_backup_ref: Option<String>,
    pub reclaimed_slot: Option<u32>,
    pub would_terminate_holders: Vec<u32>,
    pub cd_path: Option<PathBuf>,
    pub dry_run: bool,
}
/// Resolve a remove plan offline without executing it.
/// ```
/// use vibe_wt::ops_dry_run::preview_remove;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn preview_remove(
    cwd: &Path,
    env: &WtEnv,
    opts: &RemoveOptions,
    controls: Option<RemovalControls>,
) -> WtResult<RemoveDryRunReport> {
    preview_remove_with_purge(cwd, env, opts, controls, false)
}
/// Select immediate disposal instead of the configured retention period.
/// ```
/// let _ = vibe_wt::ops_dry_run::preview_remove_with_purge;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn preview_remove_with_purge(
    cwd: &Path,
    env: &WtEnv,
    opts: &RemoveOptions,
    controls: Option<RemovalControls>,
    purge_now: bool,
) -> WtResult<RemoveDryRunReport> {
    preview_remove_with_controls(cwd, env, opts, controls, purge_now, false)
}
/// Select disposal policy and explicit holder termination consent independently of hook approval.
/// ```
/// let _ = vibe_wt::ops_dry_run::preview_remove_with_controls;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn preview_remove_with_controls(
    cwd: &Path,
    env: &WtEnv,
    opts: &RemoveOptions,
    controls: Option<RemovalControls>,
    purge_now: bool,
    confirm_kill: bool,
) -> WtResult<RemoveDryRunReport> {
    crate::git::audit::without_preview_writes(|| {
        let mut offline_env = env.clone();
        offline_env.offline = true;
        let env = &offline_env;
        let mut repo = RepoContext::discover(cwd)?;
        let cfg = config(&repo, env, None)?;

        repo.lock_scope = ScanScope::for_strict(controls.is_some_and(|c| c.strict_locks));
        let target = ops_remove::resolve_remove_target(&repo, cwd, opts.target.as_deref())?;

        let doc = family::overlay_live_inventory(&family::FamilyStore::new(&repo.git_common_dir))?;
        let plan = family::remove_plan::Plan::build_readonly(
            &repo,
            &doc,
            &target,
            opts,
            controls,
            confirm_kill,
            env,
            &cfg,
            &Default::default(),
            true,
        )?;
        let secs = crate::config::load_user_prefs(env)?.trash_retention_secs;
        let retain_until_epoch_secs = (!purge_now && secs > 0)
            .then(|| (chrono::Utc::now().timestamp() as u64).saturating_add(secs));
        let nodes = subtree::nodes(&repo, env, &plan, &cfg, opts, retain_until_epoch_secs)?;
        let root = nodes.last().ok_or_else(|| invalid("empty removal plan"))?;
        let path = root.worktree_path.clone();
        let branch = root.branch.clone();
        let would_delete_branch = root.would_delete_branch;
        let unmerged_branch = root.unmerged_branch.clone();
        let would_create_backup_ref = root.would_create_backup_ref.clone();
        let reclaimed_slot = root.reclaimed_slot;
        let (reparent_rehydrated, reparent_missing) =
            family::reparent_hydrate::notices(&plan.reparent_pins);
        let mut preserved_outside_git = vec![];
        for n in &nodes {
            for file in &n.preserved_outside_git {
                preserved_outside_git.push(if nodes.len() > 1 {
                    format!(
                        "{}:{file}",
                        n.worktree_path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                    )
                } else {
                    file.clone()
                })
            }
        }
        let planned_worktrees = plan.removing_paths;
        let would_terminate_holders = plan.holders;
        let cd_path = (!opts.no_cd
            && repo
                .worktree_root
                .as_ref()
                .is_some_and(|p| canonicalize_with_parents(p) == path))
        .then(|| {
            let dir = ops_remove::fallback_cd_target(&repo, &path, &plan.default);
            SymlinkMapping::from_env(env, cwd)
                .map(|m| m.to_logical(&dir))
                .unwrap_or(dir)
        });
        Ok(RemoveDryRunReport {
            planned_resources: nodes
                .iter()
                .flat_map(|n| n.planned_resources.clone())
                .collect(),
            nodes,
            recursive: opts.recursive,
            reparent: opts.reparent,
            reparent_missing,
            reparent_rehydrated,
            retain_until_epoch_secs,
            preserved_outside_git,
            unmerged_branch,
            would_purge_immediately: retain_until_epoch_secs.is_none(),
            worktree_path: path,
            planned_worktrees,
            branch,
            would_delete_branch,
            would_create_backup_ref,
            reclaimed_slot,
            would_terminate_holders,
            cd_path,
            dry_run: true,
        })
    })
}
fn backup(branch: &str) -> String {
    preview_unified_backup_ref_name(branch)
}
fn pre(reason: impl Into<String>) -> WtError {
    WtError::MergePrecondition {
        reason: reason.into(),
    }
}
/// Read-only merge plan.
/// ```
/// use vibe_wt::ops_dry_run::MergeDryRunReport;
/// ```
#[derive(Debug, serde::Serialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct MergeDryRunReport {
    #[serde(default)]
    pub planned_resources: Vec<crate::hooks::resources::PlannedResourceCommand>,
    #[serde(default)]
    pub preserved_outside_git: Vec<String>,
    #[serde(default)]
    pub would_purge_immediately: bool,
    pub source_branch: String,
    pub target_branch: String,
    pub source_oid: String,
    pub target_oid: String,
    pub fast_forward_ready: bool,
    pub would_rebase: bool,
    pub would_squash: bool,
    pub would_create_backup_ref: Option<String>,
    pub target_worktree_to_sync: Option<PathBuf>,
    pub target_sync_overlap_verified: bool,
    pub would_remove_source_worktree: bool,
    pub preserved_reason: Option<String>,
    pub dry_run: bool,
}
/// Resolve a merge plan offline without executing it.
/// ```
/// use vibe_wt::ops_dry_run::preview_merge;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn preview_merge(cwd: &Path, env: &WtEnv, opts: &MergeOptions) -> WtResult<MergeDryRunReport> {
    preview_merge_with_purge(cwd, env, opts, false)
}
/// Select immediate disposal instead of the configured retention period.
/// ```
/// let _ = vibe_wt::ops_dry_run::preview_merge_with_purge;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn preview_merge_with_purge(
    cwd: &Path,
    env: &WtEnv,
    opts: &MergeOptions,
    purge_now: bool,
) -> WtResult<MergeDryRunReport> {
    validate_message(opts)?;
    crate::git::audit::without_preview_writes(|| {
        let mut offline_env = env.clone();
        offline_env.offline = true;
        let env = &offline_env;
        let repo = RepoContext::discover(cwd)?;
        let _cfg = config(&repo, env, None)?;

        let source = repo
            .worktree_root
            .as_deref()
            .ok_or_else(|| pre("merge requires a worktree"))?;
        let default = repo.default_branch_with_offline(true)?.branch;
        let doc = family::overlay_live_inventory(&family::FamilyStore::new(&repo.git_common_dir))?;
        let wts = repo.list_worktrees()?;
        let source_branch = wts
            .iter()
            .find(|w| w.path == source)
            .and_then(|w| w.branch.clone())
            .ok_or_else(|| pre("cannot merge detached HEAD"))?;
        let target_branch = crate::ops_merge::target_resolve::chosen(resolve_merge_target_choice(
            &repo,
            &doc,
            source,
            &source_branch,
            opts.target.as_deref(),
            &default,
        )?)?;
        ensure_unleased(&repo, source)?;
        if let Some(t) = wts.iter().find(|w| {
            source_branch != target_branch
                && w.branch.as_ref() == Some(&target_branch)
                && w.path != source
        }) {
            crate::lease::ensure_unleased_or_owned_readonly(
                &repo.git_common_dir,
                &t.path,
                env,
                "wait for the active agent to exit",
            )?;
        }
        let admin = resolve_worktree_git_dir(&repo, source)?;
        if let Some(op) = git_operation_in_progress(&admin) {
            return Err(pre(format!(
                "git `{op}` operation is already in progress in worktree"
            )));
        }
        let conflicts = ["diff-files", "--name-only", "--diff-filter=U", "-z"];
        if !repo.git_checked(source, &conflicts)?.is_empty() {
            return Err(pre("worktree contains unmerged conflict paths"));
        }
        let filtered = |p: &Path| {
            let active = crate::git::worktree_has_active_clean_filter(p)?;
            if active && !opts.squash {
                return Err(pre(format!(
                    "worktree `{}` contains files governed by external git clean/process filters; merge --dry-run refuses to treat an unfiltered comparison as clean without --squash",
                    p.display()
                )));
            }
            Ok(active)
        };
        let active = filtered(source)?;
        let dirty = crate::ops_merge::target_resolve::filter_dirty_excluding_carried_untracked(
            &repo,
            source,
            &opts.carry_paths,
        )?;
        if !dirty.is_empty() && !opts.squash {
            return Err(WtError::DirtyWorktree {
                path: source.into(),
                detail: dirty.join(", "),
            });
        }
        let local = format!("refs/heads/{target_branch}");
        let target_oid = resolve_ref_commit(&repo, &local)?
            .ok_or_else(|| pre("local target branch does not exist"))?;
        if let Some(pin) = &opts.expected_target_oid
            && pin != &target_oid
        {
            return Err(pre("target OID changed"));
        }
        let (reference, oid) = resolve_effective_target(&repo, &target_branch)?;
        if reference != local && oid != target_oid {
            return Err(pre("local target branch is behind upstream"));
        }
        let source_oid = repo.git_checked(source, &["rev-parse", "HEAD"])?;
        let ff = is_ancestor(&repo, &target_oid, &source_oid)?;
        let behind = source_oid != target_oid && is_ancestor(&repo, &source_oid, &target_oid)?;
        let advance = source_branch != target_branch
            && (opts.squash || (source_oid != target_oid && !behind));
        if advance && !ff && !opts.rebase {
            return Err(pre(format!(
                "branch `{source_branch}` is not fast-forwardable onto `{target_branch}`; re-run with `--rebase`"
            )));
        }
        let target = wts
            .iter()
            .find(|w| advance && w.branch.as_ref() == Some(&target_branch) && w.path != source)
            .map(|w| w.path.clone());
        let mut verified = true;
        if let Some(t) = &target {
            let target_filter = filtered(t)?;
            let edits = dirty_files_porcelain_z(&repo, t)?;
            if active || target_filter {
                verified = false
            } else if !edits.is_empty() {
                if !ff {
                    verified = false
                } else if dirty.is_empty() {
                    check_target_worktree_non_overlapping(&repo, t, &target_oid, &source_oid)?;
                } else {
                    let common = &repo.git_common_dir;
                    let temp = tempfile::tempdir().map_err(|e| WtError::io(source, e))?;
                    let index = temp.path().join("index");
                    let real = admin.join("index");
                    if real.try_exists().map_err(|e| WtError::io(&real, e))? {
                        fs::copy(&real, &index).map_err(|e| WtError::io(&real, e))?;
                        // A newer copy timestamp can hide same-size edits from Git's racy-index check.
                        let stamp = fs::metadata(&real)
                            .and_then(|m| m.modified())
                            .map_err(|e| WtError::io(&real, e))?;
                        fs::File::open(&index)
                            .and_then(|f| f.set_modified(stamp))
                            .map_err(|e| WtError::io(&index, e))?;
                    }
                    let git = |args: &[&str]| isolated_git(source, common, &index, args);
                    git(&["--no-optional-locks", "add", "-A"])?;
                    let tree = git(&["--no-optional-locks", "write-tree"])?;
                    let tree = String::from_utf8_lossy(&tree);
                    let dir = &common.to_string_lossy();
                    let args = [
                        "--no-optional-locks",
                        "--git-dir",
                        dir,
                        "diff",
                        "--name-only",
                        "-z",
                        &target_oid,
                        tree.trim(),
                    ];
                    let diff = isolated_git(common, common, &index, &args)?;
                    let overlaps: Vec<_> = edits
                        .into_iter()
                        .filter(|s| diff.split(|b| *b == 0).any(|p| p == s.as_bytes()))
                        .collect();
                    if !overlaps.is_empty() {
                        return Err(pre(format!(
                            "target worktree `{}` has dirty files overlapping merge changes: {}",
                            t.display(),
                            overlaps.join(", ")
                        )));
                    }
                }
            }
        }
        let mut preserved_reason = if family::merge_target::nonleaf(&doc, source)? {
            Some("merged; source worktree retained (has living children)".into())
        } else {
            check_preserve_conditions(
                &repo,
                source,
                &source_branch,
                &target_branch,
                &default,
                &wts,
                opts.keep,
            )
        };
        if preserved_reason.is_none() {
            preserved_reason = borrower_reason(&repo, source, &_cfg)?;
        }
        let preserved_outside_git = if preserved_reason.is_none()
            && !purge_now
            && !active
            && crate::config::load_user_prefs(env)?.trash_retention_secs > 0
        {
            crate::ops_trash::inspect_worktree_before_trash(
                &repo,
                source,
                &_cfg.hydrate_cache_paths,
            )?
            .planned_preserved_outside_git()
        } else {
            vec![]
        };
        Ok(MergeDryRunReport {
            planned_resources: if preserved_reason.is_none() {
                crate::ops_switch::resources::preview(
                    &repo,
                    &_cfg,
                    source,
                    &source_branch,
                    &target_branch,
                    ops_remove::unmerged::resolve_slot_for_hooks(&repo, &_cfg, source)?.0,
                    true,
                )?
            } else {
                vec![]
            },
            preserved_outside_git,
            would_purge_immediately: purge_now && preserved_reason.is_none(),
            would_create_backup_ref: opts.squash.then(|| backup(&source_branch)),
            source_branch,
            target_branch,
            source_oid,
            target_oid,
            fast_forward_ready: ff,
            would_rebase: opts.rebase,
            would_squash: opts.squash,
            target_worktree_to_sync: target,
            target_sync_overlap_verified: verified,
            would_remove_source_worktree: preserved_reason.is_none(),
            preserved_reason,
            dry_run: true,
        })
    })
}

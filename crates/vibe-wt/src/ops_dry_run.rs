specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
mod remove_merge;
use crate::{
    ops_remove::RemovalControls,
    ops_switch::{history::*, init::*},
    *,
};
pub use remove_merge::*;
use std::{
    fs,
    path::{Path, PathBuf},
};
/// Read-only switch plan.
/// ```
/// use vibe_wt::ops_dry_run::SwitchDryRunReport;
/// ```
#[derive(Debug, serde::Serialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct SwitchDryRunReport {
    pub planned_resources: Vec<crate::hooks::resources::PlannedResourceCommand>,
    pub target_path: PathBuf,
    pub cd_path: Option<PathBuf>,
    pub branch: Option<String>,
    pub would_create_worktree: bool,
    pub would_create_branch: bool,
    pub would_clobber: bool,
    pub child: bool,
    pub slot: Option<u32>,
    pub hydrated_from: Option<PathBuf>,
    pub hydrated_entries: Vec<PathBuf>,
    pub would_execute: Vec<String>,
    pub dry_run: bool,
}
/// Resolve a switch plan offline without executing it.
/// ```
/// use vibe_wt::ops_dry_run::preview_switch;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn preview_switch(
    cwd: &Path,
    env: &WtEnv,
    opts: &SwitchOptions,
) -> WtResult<SwitchDryRunReport> {
    crate::git::audit::without_preview_writes(|| {
        let mut offline_env = env.clone();
        offline_env.offline = true;
        let env = &offline_env;
        let repo = RepoContext::discover(cwd)?;
        let cfg = config(&repo, env, opts.link_mode)?;
        let wts = repo.list_worktrees()?;
        let mut opts = opts.clone();
        if opts.target.trim().is_empty() {
            if !opts.child {
                return Err(invalid("explicit switch target required"));
            }
            opts.target = allocate_unique_petname(&repo, &wts, 32)?;
            opts.create = true;
            opts.require_new_branch = true;
        }
        ops_switch::resources::validate_until(&opts)?;
        let raw = strip_trailing_slash(opts.target.trim());
        if ops_switch::review::is_review(&raw) {
            return Err(invalid("review targets require network access"));
        }
        let protected = ops_switch::preview_child_protection(&repo, &opts)?;
        let current = repo.worktree_root.as_deref();
        let default = repo.default_branch_with_offline(true)?.branch;
        let create = opts.create || opts.require_new_branch || opts.child;
        let (name, existing) = match raw.as_str() {
            "@" => (
                raw.clone(),
                Some(
                    current
                        .ok_or_else(|| invalid("missing current worktree"))?
                        .to_owned(),
                ),
            ),
            "-" => (
                raw.clone(),
                Some(read_previous_worktree(&repo.git_common_dir, current)?),
            ),
            _ => {
                let (name, hit) =
                    crate::selector::switch_target(&repo, cwd, &wts, &raw, &default, create)?;
                (name, hit.map(|w| w.path))
            }
        };
        let attached = wts.iter().find(|w| w.branch.as_deref() == Some(&name));
        let would_create_worktree = existing.is_none();
        if !would_create_worktree {
            ops_switch::resources::reject_existing(&opts)?;
        }
        let (target_path, branch, would_create_branch, would_clobber) = if let Some(path) = existing
        {
            let branch = wts
                .iter()
                .find(|w| w.path == path)
                .and_then(|w| w.branch.clone());
            (path, branch, false, false)
        } else {
            validate_branch_name(&name)?;
            let exists = branch_exists(&repo, &name)?;
            if exists && (opts.require_new_branch || attached.is_some()) {
                return Err(WtError::InvalidBranchName{name,reason:if opts.require_new_branch{"branch already exists"}else{"branch is already checked out in an existing worktree; omit `-c` to switch to it"}.into()});
            }
            if !create && !exists {
                return Err(WtError::WorktreeNotFound { query: name });
            }
            if let Some(base) = &opts.base {
                validate_branch_name(base)?;
                let rev = format!("{base}^{{commit}}");
                let args = ["rev-parse", "--verify", "--end-of-options", &rev];
                if !exists && !repo.git(cwd, &args)?.success {
                    return Err(invalid("unknown base commit"));
                }
            }
            let dest = compute_destination_path(&repo, cwd, &cfg, &name, &opts)?;
            crate::ops_switch::history::validate_candidate_worktree_path_for_branch(
                &repo,
                &wts,
                &dest,
                Some(&name),
            )?;
            let clobber = fs::symlink_metadata(&dest).is_ok();
            if clobber && !opts.clobber {
                return Err(WtError::PathOverlap {
                    candidate: dest.clone(),
                    existing: dest,
                });
            }
            (dest, Some(name), !exists, clobber)
        };
        let cfg = if would_create_worktree && !opts.no_init {
            ops_switch::resources::preview_destination(
                &repo,
                env,
                &opts,
                branch.as_deref().unwrap_or("HEAD"),
                would_create_branch,
            )?
        } else {
            cfg
        };
        let live: Vec<_> = wts.iter().map(|w| w.path.clone()).collect();
        let allocator = SlotAllocator::new(&repo.git_common_dir, &repo.repo_name, cfg.port_stride);
        let mut hydrated_from = None;
        let mut hydrated_entries = vec![];
        let slot = if would_create_worktree && !opts.no_init {
            let init = InitOptions {
                from: repo.worktree_root.clone(),
                ..Default::default()
            };
            let dest = &target_path;
            hydrated_from = choose_hydration_source(&repo, dest, &wts, &default, &init)?;
            if let Some(src) = &hydrated_from {
                use hydrate::filter::discover_hydration_candidates as discover;
                let (entries, _) = discover(&repo, src, dest, &cfg, &live, &protected)?;
                hydrated_entries = entries.into_iter().collect();
            }
            let primary = ops_remove::gates::is_main_worktree(&repo, dest);
            Some(preview_slot(&allocator, dest, primary, &live)?)
        } else {
            let alloc_map = allocator
                .list_unlocked()?
                .into_iter()
                .filter(|r| live.contains(&r.path))
                .map(|r| (r.path, r.slot))
                .collect();
            crate::resolve_effective_port_slot(&repo, &alloc_map, &target_path)
        };
        Ok(SwitchDryRunReport {
            planned_resources: if would_create_worktree && !opts.no_init {
                ops_switch::resources::preview(
                    &repo,
                    &cfg,
                    &target_path,
                    branch.as_deref().unwrap_or("HEAD"),
                    &default,
                    slot,
                    false,
                )?
            } else {
                vec![]
            },
            cd_path: compute_cd_path(env, cwd, current, &target_path, opts.no_cd),
            target_path,
            branch,
            would_create_worktree,
            would_create_branch,
            would_clobber,
            child: opts.child,
            slot,
            hydrated_from,
            hydrated_entries,
            would_execute: opts.execute,
            dry_run: true,
        })
    })
}
fn invalid(reason: &str) -> WtError {
    WtError::InvalidInput {
        field: "preview".into(),
        reason: reason.into(),
    }
}
fn config(
    repo: &RepoContext,
    env: &WtEnv,
    default_link_mode: Option<vibe_reflink::LinkMode>,
) -> WtResult<ResolvedConfig> {
    let cli = CliConfigOverrides {
        default_link_mode,
        ..Default::default()
    };
    ResolvedConfig::load(repo, repo.worktree_root.as_deref(), env, &cli)
}

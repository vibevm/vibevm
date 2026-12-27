#![deny(unsafe_code)]
//! Worktree initialization (`vwt init`) and switching/creation (`vwt switch`).
//!
//! - `vwt init` hydrates any externally created worktree (external setup hooks, raw
//!   `git worktree add`, bare or normal clones), registers the repo in
//!   [`crate::slots::RepoRegistry`], allocates a deterministic monotonic
//!   `VWT_SLOT` + `.env.vwt`, hydrates `.worktreeinclude` / `.vwt.toml` entries
//!   via `vibe-reflink`, and runs approved `pre-init` / `post-init` hooks.
//! - `vwt switch` supports shorthands `^` (default branch), `@` (current worktree),
//!   and `-` (previous worktree via `<common>/vwt/switch-history.json`), branch-first
//!   then path resolution, overlap-safe `--path`, atomic non-destructive `--clobber`
//!   (`<path>.bak.<timestamp>`), and direct TTY execution.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
mod child;
mod in_place;
pub(crate) mod in_place_tx;
pub use in_place::*;
pub use resources::{ResourcesRecreateReport, run_resources_recreate};
mod target;
use crate::{family::TransferMode, hydrate::ProtectionManifest};
pub use child::{finalize_pending_child, mark_pending_child_partial};
pub(crate) mod history;
pub(crate) mod init;
pub(crate) mod review;
#[cfg(test)]
mod uwt_tests;
use crate::config::{CliConfigOverrides, ResolvedConfig};
use crate::env::WtEnv;
use crate::error::{WtError, WtResult};
use crate::git::{
    RepoContext, WorktreeInfo, canonicalize_with_parents, validate_branch_name, worktree_add_args,
};
use crate::hooks::{HookContext, HookPhase, HookPlan};
use crate::shell::{withdraw_missing_cd_target, write_cd_directive};
pub use review::SwitchRuntime;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use vibe_reflink::LinkMode;
mod stats;
pub(crate) use history::branch_exists;
use history::{
    atomic_clobber_backup, compute_cd_path, compute_destination_path, read_previous_worktree,
    record_switch_history, spawn_execute_command, strip_trailing_slash,
};
pub use init::{InitHydratedEntry, InitOptions, InitReport, run_init, run_init_with_display};
use init::{init_worktree_without_post_init, load_approvals, register_repo_in_env};
pub use stats::{CowFallback, HydrationStats};

/// Options controlling [`run_switch`].
///
/// ```
/// use vibe_wt::ops_switch::SwitchOptions;
///
/// let opts = SwitchOptions {
///     target: "^".to_owned(),
///     ..SwitchOptions::default()
/// };
/// assert_eq!(opts.target, "^");
/// ```
#[derive(Debug, Default, Clone, PartialEq, Eq)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct SwitchOptions {
    /// Target branch, worktree path, or shorthand (`^`, `@`, `-`).
    pub target: String,
    pub until: Option<String>,
    /// Create a new branch and worktree (`-c` / `--create`).
    pub create: bool,
    /// Create a child of the calling checkout.
    pub child: bool,
    /// Copy commits only, without snapshotting the parent index.
    pub no_stash: bool,
    /// Leave publication to the embedding host after hydration.
    pub defer_family_publish: bool,
    /// Require a fresh literal branch; never attach an existing branch.
    pub require_new_branch: bool,
    /// Base git ref when creating a new branch (`--base <ref>`).
    pub base: Option<String>,
    /// Explicit destination worktree directory (`--path <dir>`).
    pub path: Option<PathBuf>,
    /// Atomically move a blocking non-worktree path to `<path>.bak.<timestamp>`.
    pub clobber: bool,
    /// Override default [`LinkMode`] for hydration.
    pub link_mode: Option<LinkMode>,
    /// Skip automatic slot allocation + hydration after creating a worktree.
    pub no_init: bool,
    /// Direct argv to spawn inside the destination worktree (`-x`/`--execute`).
    pub execute: Vec<String>,
    /// Do not write `VWT_DIRECTIVE_CD_FILE`.
    pub no_cd: bool,
    /// Ephemeral one-shot hook approval (`--yes`).
    pub yes: bool,
    /// Whether stdin/stderr are attached to an interactive TTY.
    pub is_tty: bool,
}
/// Structured result returned by [`run_switch`].
///
/// ```
/// use std::path::PathBuf;
/// use vibe_wt::ops_switch::SwitchReport;
///
/// let report = SwitchReport {
///     target_path: PathBuf::from("/ws/demo.feat"),
///     cd_path: Some(PathBuf::from("/ws/demo.feat")),
///     branch: Some("feat".to_owned()),
///     created: true, request_trust: false,
///     branch_created: true,
///     clobbered_backup: None,
///     slot: Some(1),
///     hydrated_count: 0, hydration:Default::default(),
///     skipped_dir_symlinks:Vec::new(),synced_source_mtimes:0,
///     executed_exit_code: None,
///     family_id:None,parent_family_id:None,parent_branch:None,parent_oid:None,
///     transfer_mode:None,pending_op_id:None,protected_paths:Default::default(),
/// };
/// assert!(report.created);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct SwitchReport {
    #[serde(flatten)]
    pub hydration: HydrationStats,
    /// Request a trust prompt for this destination; never permission to write trust.
    #[serde(skip)]
    pub request_trust: bool,
    /// Canonical destination worktree root.
    pub target_path: PathBuf,
    /// Directory written to `VWT_DIRECTIVE_CD_FILE` (preserving subdir & logical symlink prefix).
    pub cd_path: Option<PathBuf>,
    /// Target worktree branch name, if attached.
    pub branch: Option<String>,
    /// True if a new worktree directory was created.
    pub created: bool,
    /// True only when this switch created the local branch as well.
    #[serde(default)]
    pub branch_created: bool,
    /// Backup path created by `--clobber` if a blocking non-worktree path existed.
    pub clobbered_backup: Option<PathBuf>,
    /// Allocated `VWT_SLOT`, if initialized.
    pub slot: Option<u32>,
    /// Number of hydrated entries copied/linked during init.
    pub hydrated_count: usize,
    /// Shared or unverifiable links not cloned.
    #[serde(default)]
    pub skipped_dir_symlinks: Vec<crate::hydrate::SkippedDirSymlink>,
    /// Byte-verified sources backdated to match the donor.
    #[serde(default)]
    pub synced_source_mtimes: usize,
    /// Exit code of `-x`/`--execute` command, if executed.
    pub executed_exit_code: Option<i32>,
    /// Reserved child identity.
    #[serde(default)]
    pub family_id: Option<String>,
    /// Live parent identity at creation.
    #[serde(default)]
    pub parent_family_id: Option<String>,
    /// Pinned parent branch.
    #[serde(default)]
    pub parent_branch: Option<String>,
    /// Pinned parent commit.
    #[serde(default)]
    pub parent_oid: Option<String>,
    /// Child checkout strategy.
    #[serde(default)]
    pub transfer_mode: Option<TransferMode>,
    /// Deferred publication token.
    #[serde(default)]
    pub pending_op_id: Option<String>,
    /// Transferred or reserved paths excluded from subsequent hydration.
    #[serde(default)]
    pub protected_paths: ProtectionManifest,
}

/// Switch to an existing worktree or create a new branch worktree, honoring
/// shorthands (`^`, `@`, `-`), `--path` overlap refusal, non-destructive
/// `--clobber`, direct TTY `-x` execution, and raw-path `VWT_DIRECTIVE_CD_FILE`.
///
/// ```
/// use std::process::Command;
/// use vibe_wt::env::WtEnv;
/// use vibe_wt::ops_switch::{SwitchOptions, run_switch};
///
/// let dir = tempfile::tempdir().unwrap();
/// assert!(Command::new("git").args(["init", "-q", "-b", "main"]).current_dir(dir.path()).status().unwrap().success());
/// assert!(Command::new("git").args(["config", "user.email", "t@example.com"]).current_dir(dir.path()).status().unwrap().success());
/// assert!(Command::new("git").args(["config", "user.name", "Tester"]).current_dir(dir.path()).status().unwrap().success());
/// assert!(Command::new("git").args(["commit", "--allow-empty", "-m", "init", "-q"]).current_dir(dir.path()).status().unwrap().success());
/// let report = run_switch(dir.path(), &WtEnv::empty(), &SwitchOptions { target: "@".into(), ..SwitchOptions::default() }).unwrap();
/// assert!(!report.created);
/// assert_eq!(report.branch.as_deref(), Some("main"));
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn run_switch(cwd: &Path, env: &WtEnv, opts: &SwitchOptions) -> WtResult<SwitchReport> {
    // The compatibility entry point has no network consent or transport.
    run_switch_with_options(
        cwd,
        env,
        opts,
        &SwitchRuntime {
            offline: true,
            ..Default::default()
        },
    )
}

/// Switch with explicit network and presentation policy. Supply `ProcessCli` and/or
/// `ReqwestTransport` for standalone forge resolution, or host-bound adapters.
/// ```
/// use vibe_wt::ops_switch::{run_switch_with_options, SwitchRuntime};
/// let _switch = run_switch_with_options;
/// assert!(!SwitchRuntime::default().offline);
/// ```
pub fn run_switch_with_options(
    cwd: &Path,
    env: &WtEnv,
    opts: &SwitchOptions,
    runtime: &SwitchRuntime<'_>,
) -> WtResult<SwitchReport> {
    run_switch_observed(cwd, env, opts, runtime, &|| {})
}
/// Switch with an observation point after transfer and before source verification.
/// ```
/// let _switch=vibe_wt::ops_switch::run_switch_observed;
/// ```
#[doc(hidden)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn run_switch_observed(
    cwd: &Path,
    env: &WtEnv,
    opts: &SwitchOptions,
    runtime: &SwitchRuntime,
    before_verify: &dyn Fn(),
) -> WtResult<SwitchReport> {
    resources::validate_until(opts)?;
    let mut effective_env = env.clone();
    effective_env.offline |= runtime.offline;
    let env = &effective_env;
    if opts.create
        && let Some(branch) = opts.target.strip_prefix("project:")
    {
        return target::project(cwd, env, opts, branch);
    }
    let mut creation;
    let opts = if opts.child || opts.require_new_branch || opts.create {
        creation = opts.clone();
        creation.target = crate::selector::switch_target_name(opts.target.trim())?.to_owned();
        &creation
    } else {
        opts
    };
    if !opts.child && opts.require_new_branch && !crate::is_valid_literal_branch_name(&opts.target)
    {
        return Err(WtError::InvalidBranchName {
            name: opts.target.clone(),
            reason: "fresh branch requires a literal name".into(),
        });
    }
    let review_target = !opts.child && review::is_review(opts.target.trim());
    if review_target && env.offline {
        return Err(WtError::InvalidInput {
            field: "review target".into(),
            reason: "offline: use an existing local branch or enable forge resolution".into(),
        });
    }
    use crate::git::audit::without_preview_writes as preview;
    let repo = preview(|| RepoContext::discover(cwd))?;
    let mut named;
    let opts = if opts.child && opts.target.is_empty() {
        named = opts.clone();
        named.target = crate::allocate_unique_petname(&repo, &repo.list_worktrees()?, 32)?;
        &named
    } else {
        opts
    };
    let parent = preview(|| child::validate(&repo, opts))?;
    let raw_target = strip_trailing_slash(opts.target.trim());
    if raw_target.is_empty() {
        return Err(WtError::InvalidInput {
            field: "target".to_owned(),
            reason: "switch target must not be empty".to_owned(),
        });
    }

    let cli_ov = CliConfigOverrides {
        default_link_mode: opts.link_mode,
        ..CliConfigOverrides::default()
    };
    let cfg = ResolvedConfig::load(&repo, repo.worktree_root.as_deref(), env, &cli_ov)?;
    let phases: Vec<HookPhase> = if opts.no_init {
        vec![HookPhase::PreSwitch, HookPhase::PostSwitch]
    } else {
        vec![
            HookPhase::PreSwitch,
            HookPhase::PreInit,
            HookPhase::PostInit,
            HookPhase::PostSwitch,
        ]
    };
    let store = load_approvals(env)?;
    let approved = HookPlan::collect(&repo, repo.worktree_root.as_deref(), env, &cli_ov, &phases)?
        .approve(&store, opts.yes, opts.is_tty)?;

    let default_branch = preview(|| repo.default_branch_with_offline(env.offline))?.branch;
    let worktrees = preview(|| repo.list_worktrees())?;
    let verified = if review_target {
        Some(review::fetch_verified_review(&repo, env, opts, runtime)?)
    } else {
        None
    };
    let review_number = verified.as_ref().map(|r| r.number);
    let opts = verified.as_ref().map_or(opts, |r| &r.options);
    let raw_target = if review_target {
        opts.target.clone()
    } else {
        raw_target
    };
    let plan = preview(|| {
        resources::prepare(
            &repo,
            cwd,
            env,
            opts,
            &cfg,
            &worktrees,
            &default_branch,
            &raw_target,
            parent.as_ref(),
            review_target,
        )
    })?;
    if let Some(r) = &verified {
        r.publish_tracking_ref()?;
    }
    crate::family::ensure_initialized(&repo.git_common_dir)?;
    register_repo_in_env(&repo, env)?;
    let current_wt = repo.worktree_root.clone();

    let (slot, port_offset) = current_wt
        .as_deref()
        .map(|p| crate::ops_remove::unmerged::resolve_slot_for_hooks(&repo, &cfg, p))
        .transpose()?
        .unwrap_or((None, None));
    let pre_ctx = HookContext {
        repo: repo.repo_name.clone(),
        repo_root: repo.repo_root.clone(),
        worktree_path: current_wt.clone().unwrap_or_else(|| repo.repo_root.clone()),
        branch: current_wt
            .as_deref()
            .and_then(|cur| {
                worktrees
                    .iter()
                    .find(|w| w.path == cur)
                    .and_then(|w| w.branch.clone())
            })
            .unwrap_or_else(|| default_branch.clone()),
        target_branch: Some(default_branch.clone()),
        slot,
        port_offset,
    };
    if cfg.recipe_snapshot
        != ResolvedConfig::load(&repo, current_wt.as_deref(), env, &cli_ov)?.recipe_snapshot
    {
        return Err(crate::recipe::invalid("source recipe changed"));
    }
    approved.run_phase(HookPhase::PreSwitch, &pre_ctx)?;

    let cwd_branch = worktrees
        .iter()
        .find(|w| canonicalize_with_parents(&w.path) == canonicalize_with_parents(cwd))
        .and_then(|w| w.branch.clone());
    let (resolved, child) = if let Some(parent) = parent {
        let (res, ch) = child::create(&repo, cwd, &cfg, &worktrees, opts, parent, before_verify)?;
        (res, Some(ch))
    } else {
        (
            target::resolve_or_create_target(
                env,
                &repo,
                cwd,
                &cfg,
                &worktrees,
                &default_branch,
                &raw_target,
                opts,
                plan.as_ref().map(|v| v.oid.as_str()),
            )?,
            None,
        )
    };
    if resolved.created && !opts.child {
        let parent_branch = opts
            .create
            .then(|| opts.base.as_deref().or(cwd_branch.as_deref()))
            .flatten();
        crate::family::register_added_worktree_with_parent(
            &crate::family::FamilyStore::new(&repo.git_common_dir),
            &resolved.target_path,
            parent_branch,
        )?;
    }
    let empty = ProtectionManifest::default();
    let protected = child.as_ref().map_or(&empty, |c| &c.paths);
    let result = (|| {
        if review_target
            && opts.base.as_deref()
                != Some(&repo.git_checked(
                    &resolved.target_path,
                    &["rev-parse", "--verify", "HEAD^{commit}"],
                )?)
        {
            return Err(WtError::InvalidInput {
                field: "review checkout".into(),
                reason: "review branch changed during checkout; inspect it before switching".into(),
            });
        }

        let target_cfg;
        let cfg = if resolved.created && !opts.no_init {
            target_cfg = ResolvedConfig::load(&repo, Some(&resolved.target_path), env, &cli_ov)?;
            resources::check(&target_cfg, plan.as_ref())?;
            &target_cfg
        } else {
            &cfg
        };
        let slot;
        let mut hydration = Default::default();
        let mut hydrated_count = 0usize;
        let mut skipped_dir_symlinks = Vec::new();
        let mut synced_source_mtimes = 0;
        if resolved.created && !opts.no_init {
            let init_opts = InitOptions {
                link_mode: opts.link_mode,
                from: current_wt.clone(),
                dry_run: false,
                yes: opts.yes,
                is_tty: opts.is_tty,
            };
            let init_rep = init_worktree_without_post_init(
                &repo,
                &resolved.target_path,
                env,
                &cfg,
                &init_opts,
                &approved,
                runtime.display,
                protected,
                resolved.created,
                if resolved.created {
                    child.as_ref().and_then(child::Child::copied_dirty_paths)
                } else {
                    None
                },
            )?;
            slot = Some(init_rep.slot);
            skipped_dir_symlinks = init_rep.skipped_dir_symlinks;
            synced_source_mtimes = init_rep.synced_source_mtimes;
            hydration = init_rep.hydration;
            hydrated_count = init_rep.hydrated_entries.len();
        } else {
            slot = crate::ops_remove::unmerged::resolve_slot_for_hooks(
                &repo,
                &cfg,
                &resolved.target_path,
            )?
            .0;
        }

        if let Some(prev_wt) = current_wt.as_deref() {
            record_switch_history(&repo.git_common_dir, prev_wt, &resolved.target_path)?;
        }

        if !resolved.created {
            let _ = crate::ops_sleep::auto_wake_on_switch_if_sleeping(
                &repo,
                env,
                &resolved.target_path,
                runtime.display,
            )?;
        }
        let post_ctx = HookContext {
            repo: repo.repo_name.clone(),
            repo_root: repo.repo_root.clone(),
            worktree_path: resolved.target_path.clone(),
            branch: resolved.branch.clone().unwrap_or_else(|| "HEAD".to_owned()),
            target_branch: Some(default_branch),
            slot,
            port_offset: slot.map(|s| s.saturating_mul(u32::from(cfg.port_stride))),
        };
        let settings = crate::repo_settings::Settings::for_checkout(env, &repo.repo_root)?;
        crate::hooks::with_switch_reason(
            Some(if resolved.branch_created {
                "worktree-create"
            } else {
                "worktree-open"
            }),
            || {
                resources::finish(
                    &repo,
                    &approved,
                    &post_ctx,
                    plan.as_ref().filter(|_| resolved.created),
                    cfg,
                    runtime.display,
                    target::wait(&settings, opts),
                )
            },
        )?;
        let cd_path = compute_cd_path(
            env,
            cwd,
            current_wt.as_deref(),
            &resolved.target_path,
            opts.no_cd,
        );
        if let (Some(cd_file), Some(target_cd)) =
            (env.directive_cd_file.as_deref(), cd_path.as_deref())
        {
            write_cd_directive(cd_file, target_cd)?;
        }
        let executed_exit_code = if !opts.execute.is_empty() {
            let code = spawn_execute_command(
                &target::execute_argv(&settings, &opts.execute)?,
                &resolved.target_path,
                slot,
                slot.map(|s| s.saturating_mul(u32::from(cfg.port_stride))),
            )?;
            if let Some(cd_file) = env.directive_cd_file.as_deref() {
                withdraw_missing_cd_target(cd_file)?;
            }
            Some(code)
        } else {
            None
        };
        Ok(SwitchReport {
            request_trust: target::request_trust(env, &resolved.target_path),
            target_path: resolved.target_path,
            cd_path,
            branch: resolved.branch,
            created: resolved.created,
            branch_created: resolved.branch_created,
            clobbered_backup: resolved.clobbered_backup,
            slot,
            hydration,
            hydrated_count,
            skipped_dir_symlinks,
            synced_source_mtimes,
            executed_exit_code,
            family_id: None,
            parent_family_id: None,
            parent_branch: None,
            parent_oid: None,
            transfer_mode: None,
            pending_op_id: None,
            protected_paths: Default::default(),
        })
    })();
    let mut report = match result {
        Ok(r) => r,
        Err(e) => {
            if let Some(c) = child {
                mark_pending_child_partial(&repo, c.id())?;
            }
            return Err(e);
        }
    };
    if let Some(c) = child {
        c.finish(&repo, opts.defer_family_publish, &mut report)?;
    }
    if report.created {
        crate::lifetime::record_policy_with_origin(
            &repo.git_common_dir,
            &report.target_path,
            env,
            opts.until.as_deref(),
            review_number,
            target::creation_origin(),
        )?;
        crate::ops_sleep::clear_sleep_record(&repo.git_common_dir, &report.target_path)?;
    }
    Ok(report)
}
struct SwitchResolution {
    target_path: PathBuf,
    branch: Option<String>,
    created: bool,
    branch_created: bool,
    clobbered_backup: Option<PathBuf>,
}
pub(crate) mod resources;
pub(crate) use resources::preview_child_protection;

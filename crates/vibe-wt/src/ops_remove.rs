#![deny(unsafe_code)]
//! Worktree removal (`vwt remove`) and integrated-branch pruning (`vwt prune`).
//!
//! Enforces all 6 unconditional safety gates immediately before staging to trash:
//! 1. Bidirectional ownership backlink (`<path>/.git` <-> `<common>/worktrees/<id>` — `--force` NEVER skips)
//! 2. On-disk `<git_dir>/locked` check (`--force` NEVER overrides)
//! 3. Main worktree guard (`--force` NEVER skips)
//! 4. Nested worktree `BTreeSet` range guard (`--force` NEVER skips)
//! 5. Default branch guard (unless `-D` / `--force-delete`)
//! 6. Dirty worktree check — with `--force`, commits dirty tree into
//!    `refs/vwt-backup/<branch>` via a temporary index first (refusing removal on failure).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

pub(crate) mod branch_delete;
pub mod clean_leaf;
pub use clean_leaf::{CleanLeafVerdict, classify_clean_leaf_place};
pub(crate) mod unmerged;
use branch_delete::maybe_delete_branch;
pub use unmerged::{RemovedNodeSummary, ReparentMissingNotice, UnmergedBranchNotice};
pub(crate) mod gates;
mod prune;
mod prune_branches;
pub mod prune_policy;
pub(crate) mod task;
pub use prune_branches::*;
pub(crate) mod prune_lifecycle;

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config::{ApprovalsStore, CliConfigOverrides, ResolvedConfig};
use crate::env::WtEnv;
use crate::error::{WtError, WtResult};
use crate::git::{RepoContext, WorktreeInfo, canonicalize_with_parents};
use crate::hooks::{ApprovedHookPlan, HookContext, HookPhase, HookPlan};
use crate::ops_trash::{
    TrashStageOptions, publish_staged_trash_ready, remove_tree_nofollow, stage_worktree_deferred,
};
use crate::shell::{SymlinkMapping, write_cd_directive};
use crate::slots::SlotAllocator;

pub(crate) use prune::run_prune_observed;

/// Embedding host notification after a checkout is removed.
pub type OnRemoved<'a> = dyn Fn(&Path, &[PathBuf]) + 'a;

pub use prune::{
    DEFAULT_PRUNE_MIN_AGE_SECS, PruneCandidate, PruneOptions, PruneReport, PruneSkipped,
    parse_duration_secs, run_prune,
};

use gates::{
    VerifiedWorktreeAdmin, create_backup_commit, dirty_files_porcelain_z, find_nested_worktree,
    is_locked_on_disk, is_main_worktree, verify_ownership_backlink,
};

/// Options controlling [`run_remove`].
///
/// ```
/// use vibe_wt::ops_remove::RemoveOptions;
///
/// assert!(!RemoveOptions::default().force);
/// ```
#[derive(Debug, Default, Clone, PartialEq, Eq)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct RemoveOptions {
    /// Exact task-folder teardown plan hash, independent of hook consent.
    pub apply: Option<String>,
    /// Promote direct children after successful removal.
    pub reparent: bool,
    /// Remove an integrated subtree in postorder.
    pub recursive: bool,
    /// Target branch name, worktree path, or `@` (defaults to current worktree).
    pub target: Option<String>,
    /// Allow removing a dirty worktree after recording `refs/vwt-backup/<branch>`.
    pub force: bool,
    /// Allow deleting an unmerged branch or the default branch (`-D` / `--force-delete`).
    pub force_delete: bool,
    /// Retain the local git branch after removing the worktree directory.
    pub keep_branch: bool,
    /// Drain trash synchronously in the foreground instead of spawning a background drainer.
    pub foreground: bool,
    /// Do not write `VWT_DIRECTIVE_CD_FILE` even when removing the current worktree.
    pub no_cd: bool,
    /// Ephemeral one-shot hook approval (`--yes`).
    pub yes: bool,
    /// Whether stdin/stderr are attached to an interactive TTY.
    pub is_tty: bool,
}

/// Structured result returned by [`run_remove`].
///
/// ```
/// use std::path::PathBuf;
/// use vibe_wt::ops_remove::RemoveReport;
///
/// let report = RemoveReport {
///     trash_id:None, retain_until_epoch_secs:None, removed_nodes:vec![],
///     reparent_rehydrated:vec![], reparent_missing:vec![],
///     preserved_outside_git: vec![],
///     undo_id:None,purged_immediately: false,
///     unmerged_branch: None,
///     cancelled_hook_runs: vec![],
///     worktree_path: PathBuf::from("/ws/demo.feat"),
///     branch: Some("feat".to_owned()),
///     branch_deleted: true,
///     backup_ref: None,
///     reclaimed_slot: Some(1),
///     cd_path: None,
///     foreground_drained: true,
/// };
/// assert_eq!(report.reclaimed_slot, Some(1));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct RemoveReport {
    #[serde(default)]
    pub undo_id: Option<String>,
    #[serde(default)]
    pub trash_id: Option<String>,
    #[serde(default)]
    pub retain_until_epoch_secs: Option<u64>,
    #[serde(default)]
    pub removed_nodes: Vec<RemovedNodeSummary>,
    #[serde(default)]
    pub reparent_rehydrated: Vec<String>,
    #[serde(default)]
    pub reparent_missing: Vec<ReparentMissingNotice>,
    #[serde(default)]
    pub preserved_outside_git: Vec<String>,
    #[serde(default)]
    pub purged_immediately: bool,
    #[serde(default)]
    pub unmerged_branch: Option<crate::ops_remove::UnmergedBranchNotice>,
    #[serde(default)]
    pub cancelled_hook_runs: Vec<String>,
    /// Canonical path of the removed worktree.
    pub worktree_path: PathBuf,
    /// Branch checked out by the worktree, if any.
    pub branch: Option<String>,
    /// Whether the local git branch was also deleted.
    pub branch_deleted: bool,
    /// `refs/vwt-backup/<branch>` recorded before forced dirty removal, if any.
    pub backup_ref: Option<String>,
    /// Reclaimed monotonic `VWT_SLOT`, if one was assigned.
    pub reclaimed_slot: Option<u32>,
    /// Fallback CD target written to `VWT_DIRECTIVE_CD_FILE`, if any.
    pub cd_path: Option<PathBuf>,
    /// True when trash was drained synchronously in the foreground.
    pub foreground_drained: bool,
}

/// Safely remove a linked worktree after enforcing all 6 unconditional safety gates.
///
/// ```
/// use std::process::Command;
/// use vibe_wt::env::WtEnv;
/// use vibe_wt::ops_remove::{RemoveOptions, run_remove};
///
/// let dir = tempfile::tempdir().unwrap();
/// assert!(Command::new("git").args(["init", "-q", "-b", "main"]).current_dir(dir.path()).status().unwrap().success());
/// assert!(Command::new("git").args(["config", "user.email", "t@example.com"]).current_dir(dir.path()).status().unwrap().success());
/// assert!(Command::new("git").args(["config", "user.name", "Tester"]).current_dir(dir.path()).status().unwrap().success());
/// assert!(Command::new("git").args(["commit", "--allow-empty", "-m", "init", "-q"]).current_dir(dir.path()).status().unwrap().success());
/// // Main worktree is unconditionally protected even with --force:
/// let err = run_remove(dir.path(), &WtEnv::empty(), &RemoveOptions { force: true, ..RemoveOptions::default() }).unwrap_err();
/// assert!(err.to_string().contains("main-worktree"));
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn run_remove(cwd: &Path, env: &WtEnv, opts: &RemoveOptions) -> WtResult<RemoveReport> {
    run_remove_guarded(cwd, env, opts, None)
}
/// Explicit removal controls, separate from the legacy options and never implied by force.
/// ```
/// assert!(!vibe_wt::ops_remove::RemovalControls::default().kill_holders);
/// ```
#[derive(Default, Debug, Clone, Copy)]
pub struct RemovalControls {
    pub strict_locks: bool,
    pub reap: bool,
    pub kill_holders: bool,
    pub wait: std::time::Duration,
}
/// Remove after inspecting holders; `None` preserves the legacy entry point.
/// ```
/// let _guarded=vibe_wt::ops_remove::run_remove_guarded;
/// ```
pub fn run_remove_guarded(
    cwd: &Path,
    env: &WtEnv,
    opts: &RemoveOptions,
    controls: Option<RemovalControls>,
) -> WtResult<RemoveReport> {
    run_remove_observed(cwd, env, opts, controls, None)
}

/// The guarded removal path with an optional post-removal host notification.
pub fn run_remove_observed(
    cwd: &Path,
    env: &WtEnv,
    opts: &RemoveOptions,
    controls: Option<RemovalControls>,
    on_removed: Option<&OnRemoved>,
) -> WtResult<RemoveReport> {
    run_remove_observed_with_purge(cwd, env, opts, controls, false, on_removed)
}
/// Select immediate disposal instead of the configured retention period.
/// ```
/// let _ = vibe_wt::ops_remove::run_remove_observed_with_purge;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn run_remove_observed_with_purge(
    cwd: &Path,
    env: &WtEnv,
    opts: &RemoveOptions,
    controls: Option<RemovalControls>,
    purge_now: bool,
    on_removed: Option<&OnRemoved>,
) -> WtResult<RemoveReport> {
    run_remove_with_controls(cwd, env, opts, controls, purge_now, false, on_removed)
}
/// Select disposal policy and explicit holder termination consent independently of hook approval.
/// ```
/// let _ = vibe_wt::ops_remove::run_remove_with_controls;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn run_remove_with_controls(
    cwd: &Path,
    env: &WtEnv,
    opts: &RemoveOptions,
    controls: Option<RemovalControls>,
    purge_now: bool,
    confirm_kill: bool,
    on_removed: Option<&OnRemoved>,
) -> WtResult<RemoveReport> {
    if let Some(report) = task::remove(cwd, env, opts, controls, on_removed)? {
        return Ok(report);
    }
    let (repo, cfg, approved, target_wt) = crate::git::audit::without_preview_writes(|| {
        let mut repo = RepoContext::discover(cwd)?;
        repo.lock_scope =
            crate::lock_guard::ScanScope::for_strict(controls.is_some_and(|c| c.strict_locks));
        let cli_ov = CliConfigOverrides::default();
        let cfg = ResolvedConfig::load(&repo, repo.worktree_root.as_deref(), env, &cli_ov)?;
        let store = load_approvals(env)?;
        let approved = HookPlan::collect(
            &repo,
            repo.worktree_root.as_deref(),
            env,
            &cli_ov,
            &[HookPhase::PreRemove, HookPhase::PostRemove],
        )?
        .approve(&store, opts.yes, opts.is_tty)?;

        let target_wt = resolve_remove_target(&repo, cwd, opts.target.as_deref())?;
        Ok((repo, cfg, approved, target_wt))
    })?;
    crate::family::remove_exec::run_with_options(
        &repo,
        cwd,
        env,
        &cfg,
        &target_wt,
        opts,
        &approved,
        controls,
        crate::family::remove_exec::RemovalPolicy {
            direct: true,
            purge_now,
            confirm_kill,
        },
        None,
        None,
        on_removed,
    )
}

pub(crate) use unmerged::remove_worktree_from_merge;
#[allow(clippy::too_many_arguments)]
pub(crate) fn remove_impl(
    repo: &RepoContext,
    cwd: &Path,
    env: &WtEnv,
    cfg: &ResolvedConfig,
    target_wt: &WorktreeInfo,
    opts: &RemoveOptions,
    approved: &ApprovedHookPlan,
    controls: Option<RemovalControls>,
    default_branch: &str,
    integration_branch: &str,
    purge_now: bool,
    confirm_kill: bool,
    guard: &crate::family::remove_exec::Guard,
    resources: Option<&crate::hooks::resources::ApprovedResourcePlan>,
    on_removed: Option<&OnRemoved>,
) -> WtResult<RemoveReport> {
    if guard.direct {
        unmerged::refuse_current_worktrees(cwd, &guard.remaining_paths)?;
    }
    let removed_key_path = on_removed
        .map(|_| {
            target_wt.path.canonicalize().map_err(|source| WtError::Io {
                path: target_wt.path.clone(),
                source,
            })
        })
        .transpose()?;
    let canon_wt = canonicalize_with_parents(&target_wt.path);

    let branch_label = target_wt
        .branch
        .clone()
        .unwrap_or_else(|| "detached".to_owned());

    let _pre_admin = check_all_six_gates(
        repo,
        &canon_wt,
        target_wt.branch.as_deref(),
        default_branch,
        opts,
        false,
    )?;

    let unmerged_branch = guard.item.notice(repo, opts)?;
    let cancelled_hook_runs = crate::hooks::cancel_worktree_hooks(
        &repo.git_common_dir,
        &canon_wt,
        std::time::Duration::from_secs(5),
    )?
    .cancelled;
    let (slot, port_offset) = unmerged::resolve_slot_for_hooks(repo, cfg, &canon_wt)?;
    let deferred = controls.is_some_and(|c| c.reap);
    if let Some(c) = controls {
        crate::lock_guard::clear_with_consent(
            repo,
            &canon_wt,
            c.wait,
            c.kill_holders,
            confirm_kill,
            opts.is_tty,
        )?;
    }
    let hook_ctx = HookContext {
        repo: repo.repo_name.clone(),
        repo_root: repo.repo_root.clone(),
        worktree_path: canon_wt.clone(),
        branch: branch_label.clone(),
        target_branch: Some(integration_branch.to_owned()),
        slot,
        port_offset,
    };
    approved.run_phase(HookPhase::PreRemove, &hook_ctx)?;
    prune_lifecycle::run_remove_resource_down(repo, resources, &hook_ctx)?;

    // Re-check ALL 6 unconditional gates immediately before rename.
    let (admin, mut backup_ref) = check_all_six_gates(
        repo,
        &canon_wt,
        target_wt.branch.as_deref(),
        default_branch,
        opts,
        true,
    )?;

    // Stop `git fsmonitor--daemon` BEFORE rename (prevents Windows directory handle lock!).
    let stage = unmerged::stage_options(repo, env, cfg, &canon_wt, purge_now)?;
    let immediate = stage.retention.is_none();
    let _ = repo.git(&canon_wt, &["fsmonitor--daemon", "stop"]);

    let removing_current = !guard.direct
        && repo
            .worktree_root
            .as_deref()
            .is_some_and(|cur| canonicalize_with_parents(cur) == canon_wt);

    let fallback_dir = fallback_cd_target(repo, &canon_wt, default_branch);
    let cd_path = if removing_current && !opts.no_cd {
        let mapped = SymlinkMapping::from_env(env, cwd)
            .map(|m| m.to_logical(&fallback_dir))
            .unwrap_or_else(|| fallback_dir.clone());
        if let Some(cd_file) = env.directive_cd_file.as_deref() {
            write_cd_directive(cd_file, &mapped)?;
        }
        Some(mapped)
    } else {
        None
    };

    // A Windows process holds a directory handle on its actual CWD. The
    // caller's `cwd` argument may differ, and --no-cd only governs the shell.
    #[cfg(windows)]
    {
        let process_cwd = std::env::current_dir().map_err(|err| WtError::io(cwd, err))?;
        if !guard.direct && canonicalize_with_parents(&process_cwd).starts_with(&canon_wt) {
            std::env::set_current_dir(&repo.git_common_dir)
                .map_err(|err| WtError::io(&repo.git_common_dir, err))?;
        }
    }

    let leave_placeholder = removing_current && !opts.foreground;
    let trash = crate::family::reparent_hydrate::with_staging(repo, &canon_wt, guard.plan, || {
        if guard.direct {
            unmerged::refuse_current_worktrees(cwd, &guard.remaining_paths)?;
        }
        if controls.is_some() || opts.recursive {
            crate::lock_guard::require(
                &[(&canon_wt, &admin.wt_admin_dir)],
                std::time::Duration::ZERO,
                repo.lock_scope,
            )?;
        }
        guard.check(repo, &branch_label)?;
        unmerged::verify_pre_stage_autoclean(&canon_wt)?;
        guard.reserve(opts.reparent)?;
        stage_worktree_deferred(
            &repo.git_common_dir,
            &canon_wt,
            &admin.reg_id,
            &TrashStageOptions {
                leave_placeholder,
                branch: target_wt.branch.clone(),
                slot,
                ..stage
            },
        )
    })?;
    let trash_id = Some(trash.id().to_owned());
    let retain_until_epoch_secs = trash.retain_until_epoch_secs();
    let preserved_outside_git = trash.preserved_outside_git().to_vec();
    remove_tree_nofollow(&admin.wt_admin_dir)?;
    let staged = publish_staged_trash_ready(&repo.git_common_dir, trash)?;
    prune_lifecycle::clear_removed_worktree_lifecycle(&repo.git_common_dir, &canon_wt)?;
    if let (Some(notify), Some(path)) = (on_removed, removed_key_path) {
        notify(&repo.git_common_dir, std::slice::from_ref(&path));
    }

    let allocator = SlotAllocator::new(&repo.git_common_dir, &repo.repo_name, cfg.port_stride);
    let post_res = (|| -> WtResult<_> {
        let drained = unmerged::drain_staged_trash(
            &repo.git_common_dir,
            &staged,
            immediate,
            deferred,
            opts.foreground,
        )?;
        let deleted = match guard.item.integration_check.as_ref() {
            Some(p) if !opts.keep_branch => {
                maybe_delete_branch(repo, p, opts.force_delete, &mut backup_ref)?
            }
            _ => false,
        };
        approved.run_phase(
            HookPhase::PostRemove,
            &HookContext {
                worktree_path: fallback_dir,
                ..hook_ctx
            },
        )?;
        Ok((deleted, drained))
    })();
    let release = allocator.release(&canon_wt);
    let (branch_deleted, foreground_drained) = post_res?;
    let reclaimed_slot = release?;
    Ok(RemoveReport {
        undo_id: None,
        trash_id,
        retain_until_epoch_secs,
        removed_nodes: vec![],
        reparent_rehydrated: vec![],
        reparent_missing: vec![],
        preserved_outside_git,
        unmerged_branch,
        cancelled_hook_runs,
        purged_immediately: immediate,
        worktree_path: canon_wt,
        branch: target_wt.branch.clone(),
        branch_deleted,
        backup_ref,
        reclaimed_slot,
        cd_path,
        foreground_drained,
    })
}

pub(crate) fn check_all_six_gates(
    repo: &RepoContext,
    canon_wt: &Path,
    branch: Option<&str>,
    default_branch: &str,
    opts: &RemoveOptions,
    create_backup: bool,
) -> WtResult<(VerifiedWorktreeAdmin, Option<String>)> {
    if is_main_worktree(repo, canon_wt) {
        return Err(WtError::SafetyGate {
            gate: "main-worktree".to_owned(),
            path: canon_wt.to_path_buf(),
            reason: "cannot remove the primary/main repository worktree".to_owned(),
        });
    }

    let admin = verify_ownership_backlink(repo, canon_wt)?;

    if is_locked_on_disk(&admin.wt_admin_dir) {
        return Err(WtError::SafetyGate {
            gate: "locked".to_owned(),
            path: canon_wt.to_path_buf(),
            reason: format!(
                "worktree is locked on disk at `{}`; run `git worktree unlock` first",
                admin.wt_admin_dir.join("locked").display()
            ),
        });
    }

    let all_wts = repo.list_worktrees()?;
    if let Some(nested) = find_nested_worktree(canon_wt, &all_wts) {
        return Err(WtError::SafetyGate {
            gate: "nested-worktree".to_owned(),
            path: canon_wt.to_path_buf(),
            reason: format!(
                "worktree contains nested worktree `{}`; remove nested worktrees first",
                nested.display()
            ),
        });
    }

    if branch == Some(default_branch) && !opts.force_delete && !opts.keep_branch {
        return Err(WtError::SafetyGate {
            gate: "default-branch".to_owned(),
            path: canon_wt.to_path_buf(),
            reason: format!(
                "worktree holds default branch `{default_branch}`; pass `--keep-branch` to remove only this folder, or `-D`/`--force-delete` to delete the branch"
            ),
        });
    }

    if crate::git::audit::is_preview()
        && !opts.force
        && crate::git::worktree_has_active_clean_filter(canon_wt)?
    {
        return Err(WtError::SafetyGate {
               gate: "external-filter".to_owned(),
               path: canon_wt.to_path_buf(),
               reason: "worktree contains files governed by external git clean/process filters; remove --dry-run refuses to treat an unfiltered comparison as clean (pass --force to preview forced removal)".to_owned(),
           });
    }
    let dirty = if crate::git::audit::is_preview()
        && crate::git::worktree_has_active_clean_filter(canon_wt)?
    {
        vec![]
    } else {
        dirty_files_porcelain_z(repo, canon_wt)?
    };
    let backup_ref = if unmerged::is_active_autoclean_for(canon_wt) {
        unmerged::verify_pre_stage_autoclean(canon_wt)?;
        None
    } else if !dirty.is_empty() {
        if !opts.force {
            let preview: String = dirty.iter().take(5).cloned().collect::<Vec<_>>().join(", ");
            return Err(WtError::DirtyWorktree {
                path: canon_wt.to_path_buf(),
                detail: format!(
                    "{} path{}: {preview}",
                    dirty.len(),
                    if dirty.len() == 1 { "" } else { "s" }
                ),
            });
        }
        if create_backup {
            let label = branch.unwrap_or("detached");
            let ref_name = create_backup_commit(
                repo,
                canon_wt,
                label,
                &format!("vwt backup before forced removal of `{label}`"),
            )?;
            Some(ref_name)
        } else {
            None
        }
    } else {
        None
    };

    Ok((admin, backup_ref))
}

pub(crate) use unmerged::{fallback_cd_target, load_approvals, resolve_remove_target};

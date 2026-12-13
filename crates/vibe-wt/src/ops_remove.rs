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

mod branch_delete;
use branch_delete::maybe_delete_branch;
pub(crate) mod gates;
mod prune;

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config::{ApprovalsStore, CliConfigOverrides, ResolvedConfig};
use crate::env::WtEnv;
use crate::error::{WtError, WtResult};
use crate::git::{RepoContext, WorktreeInfo, canonicalize_with_parents};
use crate::hooks::{ApprovedHookPlan, HookContext, HookPhase, HookPlan};
use crate::ops_trash::{drain_trash, remove_tree_nofollow, spawn_background_drain, stage_pending};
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
/// let opts = RemoveOptions::default();
/// assert!(!opts.force);
/// assert!(!opts.force_delete);
/// ```
#[derive(Debug, Default, Clone, PartialEq, Eq)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct RemoveOptions {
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
    crate::family::remove_exec::run(
        &repo, cwd, env, &cfg, &target_wt, opts, &approved, controls, on_removed,
    )
}

pub(crate) fn remove_worktree_with_plan(
    repo: &RepoContext,
    cwd: &Path,
    env: &WtEnv,
    cfg: &ResolvedConfig,
    target_wt: &WorktreeInfo,
    opts: &RemoveOptions,
    approved: &ApprovedHookPlan,
) -> WtResult<RemoveReport> {
    crate::family::remove_exec::run(repo, cwd, env, cfg, target_wt, opts, approved, None, None)
}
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
    guard: &crate::family::remove_exec::Guard,
    on_removed: Option<&OnRemoved>,
) -> WtResult<RemoveReport> {
    let removed_key_path = on_removed
        .map(|_| {
            target_wt.path.canonicalize().map_err(|source| WtError::Io {
                path: target_wt.path.clone(),
                source,
            })
        })
        .transpose()?;
    let canon_wt = canonicalize_with_parents(&target_wt.path);
    let integration_branch = guard.pin.map_or(default_branch, |p| p.branch.as_str());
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

    let deferred = controls.is_some_and(|c| c.reap);
    if let Some(c) = controls {
        crate::lock_guard::clear_with_consent(
            repo,
            &canon_wt,
            c.wait,
            c.kill_holders,
            opts.yes,
            opts.is_tty,
        )?;
    }
    let hook_ctx = HookContext {
        repo: repo.repo_name.clone(),
        repo_root: repo.repo_root.clone(),
        worktree_path: canon_wt.clone(),
        branch: branch_label.clone(),
        target_branch: Some(integration_branch.to_owned()),
        slot: None,
        port_offset: None,
    };
    approved.run_phase(HookPhase::PreRemove, &hook_ctx)?;

    // Re-check ALL 6 unconditional gates immediately before rename.
    let (admin, backup_ref) = check_all_six_gates(
        repo,
        &canon_wt,
        target_wt.branch.as_deref(),
        default_branch,
        opts,
        true,
    )?;

    // Stop `git fsmonitor--daemon` BEFORE rename (prevents Windows directory handle lock!).
    let _ = repo.git(&canon_wt, &["fsmonitor--daemon", "stop"]);

    let removing_current = repo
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
        if canonicalize_with_parents(&process_cwd).starts_with(&canon_wt) {
            std::env::set_current_dir(&repo.git_common_dir)
                .map_err(|err| WtError::io(&repo.git_common_dir, err))?;
        }
    }

    let leave_placeholder = removing_current && !opts.foreground;
    if controls.is_some() || guard.pin.is_some() {
        crate::lock_guard::require(
            &[(&canon_wt, &admin.wt_admin_dir)],
            std::time::Duration::ZERO,
            repo.lock_scope,
        )?;
    }
    guard.check(repo)?;
    let staged = stage_pending(
        &repo.git_common_dir,
        &canon_wt,
        &admin.reg_id,
        leave_placeholder,
        deferred,
    )?;

    // Unlink ONLY the single `<common>/worktrees/<id>` directory (NEVER repo-wide `git worktree prune`!).
    remove_tree_nofollow(&admin.wt_admin_dir)?;
    if let (Some(notify), Some(path)) = (on_removed, removed_key_path) {
        notify(&repo.git_common_dir, std::slice::from_ref(&path));
    }

    let allocator = SlotAllocator::new(&repo.git_common_dir, &repo.repo_name, cfg.port_stride);
    let reclaimed_slot = allocator.release(&canon_wt)?;

    let branch_deleted = if !opts.keep_branch {
        if let Some(branch) = target_wt.branch.as_deref()
            && guard.pin.is_some()
        {
            guard.delete_integrated_ref(repo, branch)?
        } else if let Some(branch) = target_wt.branch.as_deref() {
            maybe_delete_branch(repo, branch, default_branch, opts.force_delete)?
        } else {
            false
        }
    } else {
        false
    };

    if !staged.removed_in_place {
        crate::ops_trash::ledger::ready(&repo.git_common_dir, &staged.staged_path)?;
    }
    let foreground_drained = if deferred {
        if !spawn_background_drain(&repo.git_common_dir, staged.placeholder_path.as_deref())? {
            eprintln!("Trash queued; run vwt trash empty to drain it.");
        }
        false
    } else if opts.foreground
        || !spawn_background_drain(&repo.git_common_dir, staged.placeholder_path.as_deref())?
    {
        let _ = drain_trash(&repo.git_common_dir, true)?;
        true
    } else {
        false
    };

    let post_ctx = HookContext {
        worktree_path: fallback_dir,
        ..hook_ctx
    };
    approved.run_phase(HookPhase::PostRemove, &post_ctx)?;

    Ok(RemoveReport {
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

    if branch == Some(default_branch) && !opts.force_delete {
        return Err(WtError::SafetyGate {
            gate: "default-branch".to_owned(),
            path: canon_wt.to_path_buf(),
            reason: format!(
                "worktree holds default branch `{default_branch}`; pass `-D`/`--force-delete` to override"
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
    let dirty = dirty_files_porcelain_z(repo, canon_wt)?;
    let backup_ref = if !dirty.is_empty() {
        if !opts.force {
            let preview: String = dirty.iter().take(5).cloned().collect::<Vec<_>>().join(", ");
            return Err(WtError::DirtyWorktree {
                path: canon_wt.to_path_buf(),
                detail: format!("{} path(s): {preview}", dirty.len()),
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

pub(crate) fn resolve_remove_target(
    repo: &RepoContext,
    cwd: &Path,
    target: Option<&str>,
) -> WtResult<WorktreeInfo> {
    let worktrees = repo.list_worktrees()?;
    let trimmed = target
        .map(|t| {
            let s = t.trim();
            if s.len() > 1 {
                s.trim_end_matches(['/', '\\'])
            } else {
                s
            }
        })
        .filter(|s| !s.is_empty());

    match trimmed {
        None | Some("@") => {
            let cur = repo
                .worktree_root
                .as_deref()
                .ok_or_else(|| WtError::WorktreeNotFound {
                    query: "@".to_owned(),
                })?;
            let canon_cur = canonicalize_with_parents(cur);
            worktrees
                .into_iter()
                .find(|w| w.path == canon_cur)
                .ok_or_else(|| WtError::WorktreeNotFound {
                    query: canon_cur.display().to_string(),
                })
        }
        Some(query) => {
            if let Some(found) = worktrees
                .iter()
                .find(|w| w.branch.as_deref() == Some(query))
            {
                return Ok(found.clone());
            }
            let as_path = {
                let p = Path::new(query);
                if p.is_absolute() {
                    canonicalize_with_parents(p)
                } else {
                    canonicalize_with_parents(&cwd.join(p))
                }
            };
            if let Some(found) = worktrees.into_iter().find(|w| w.path == as_path) {
                return Ok(found);
            }
            Err(WtError::WorktreeNotFound {
                query: query.to_owned(),
            })
        }
    }
}

pub(crate) fn fallback_cd_target(
    repo: &RepoContext,
    removed_wt: &Path,
    default_branch: &str,
) -> PathBuf {
    if let Ok(wts) = repo.list_worktrees() {
        if let Some(def_wt) = wts
            .iter()
            .find(|w| w.branch.as_deref() == Some(default_branch) && w.path != removed_wt)
        {
            return def_wt.path.clone();
        }
        if let Some(other) = wts.iter().find(|w| w.path != removed_wt) {
            return other.path.clone();
        }
    }
    repo.repo_root.clone()
}

pub(crate) fn load_approvals(env: &WtEnv) -> WtResult<ApprovalsStore> {
    match env.approvals_path() {
        Some(path) => ApprovalsStore::load(&path),
        None => Ok(ApprovalsStore::default()),
    }
}

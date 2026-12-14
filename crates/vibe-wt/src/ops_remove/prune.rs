//! Integrated-branch worktree pruning (`vwt prune`) with `--min-age` guard and
//! orphaned `VWT_SLOT` reclamation.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::config::{CliConfigOverrides, ResolvedConfig};
use crate::env::WtEnv;
use crate::error::{WtError, WtResult};
use crate::git::RepoContext;
use crate::git::integration::{IntegrationReason, check_branch_integration};
use crate::hooks::{ApprovedHookPlan, HookPhase, HookPlan};
use crate::ops_remove::gates::{
    dirty_files_porcelain_z, find_nested_worktree, is_locked_on_disk, is_main_worktree,
    verify_ownership_backlink,
};
use crate::ops_remove::{OnRemoved, RemoveOptions, load_approvals};
use crate::slots::SlotAllocator;

/// Default minimum worktree age for `vwt prune` (1 day = 86,400 seconds).
pub const DEFAULT_PRUNE_MIN_AGE_SECS: u64 = 86_400;

/// Options controlling [`run_prune`].
///
/// ```
/// use vibe_wt::ops_remove::{DEFAULT_PRUNE_MIN_AGE_SECS, PruneOptions};
///
/// let opts = PruneOptions::default();
/// assert_eq!(opts.min_age_secs, DEFAULT_PRUNE_MIN_AGE_SECS);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct PruneOptions {
    /// Report candidates without deleting worktrees or reclaiming slots.
    pub dry_run: bool,
    /// Minimum age in seconds before an integrated worktree becomes eligible for pruning.
    pub min_age_secs: u64,
    /// Drain staged trash synchronously in the foreground.
    pub foreground: bool,
    /// Ephemeral one-shot hook approval (`--yes`).
    pub yes: bool,
    /// Whether stdin/stderr are attached to an interactive TTY.
    pub is_tty: bool,
}

impl Default for PruneOptions {
    fn default() -> Self {
        Self {
            dry_run: false,
            min_age_secs: DEFAULT_PRUNE_MIN_AGE_SECS,
            foreground: false,
            yes: false,
            is_tty: false,
        }
    }
}

/// Per-worktree decision recorded by [`run_prune`].
///
/// ```
/// use std::path::PathBuf;
/// use vibe_wt::git::integration::IntegrationReason;
/// use vibe_wt::ops_remove::PruneCandidate;
///
/// let cand = PruneCandidate {
///     worktree_path: PathBuf::from("/ws/demo.old"),
///     branch: "old".to_owned(),
///     integration: IntegrationReason::SameCommit,
///     removed: false,
///     reclaimed_slot: None,
/// };
/// assert_eq!(cand.branch, "old");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct PruneCandidate {
    /// Worktree directory path.
    pub worktree_path: PathBuf,
    /// Integrated branch name.
    pub branch: String,
    /// Integration tier that proved the branch is merged.
    pub integration: IntegrationReason,
    /// True if removed during this invocation (`false` under `--dry-run`).
    pub removed: bool,
    /// Reclaimed slot number, if removed.
    pub reclaimed_slot: Option<u32>,
}

/// Skipped worktree entry recorded by [`run_prune`].
///
/// ```
/// use std::path::PathBuf;
/// use vibe_wt::ops_remove::PruneSkipped;
///
/// let skip = PruneSkipped {
///     worktree_path: PathBuf::from("/ws/demo.wip"),
///     branch: Some("wip".to_owned()),
///     reason: "younger than min-age".to_owned(),
/// };
/// assert_eq!(skip.reason, "younger than min-age");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct PruneSkipped {
    /// Worktree directory path.
    pub worktree_path: PathBuf,
    /// Branch name if attached.
    pub branch: Option<String>,
    /// Reason the worktree was retained.
    pub reason: String,
}

/// Structured summary returned by [`run_prune`].
///
/// ```
/// use vibe_wt::ops_remove::PruneReport;
///
/// let report = PruneReport::default();
/// assert!(report.candidates.is_empty());
/// ```
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct PruneReport {
    #[serde(default)]
    pub expired_backup_refs_pruned: usize,
    #[serde(default)]
    pub expired_journal_entries_pruned: usize,
    #[serde(default)]
    pub preserved_unknown_age_backup_refs: usize,
    #[serde(default)]
    pub failed_backup_ref_deletions: Vec<String>,
    /// Whether `--dry-run` was enabled.
    pub dry_run: bool,
    /// Minimum age threshold in seconds.
    pub min_age_secs: u64,
    /// Integrated worktrees matched (and removed unless `dry_run`).
    pub candidates: Vec<PruneCandidate>,
    /// Non-primary worktrees skipped along with reasons.
    pub skipped: Vec<PruneSkipped>,
    /// Orphaned slots reclaimed for already-vanished worktrees.
    pub reclaimed_orphan_slots: Vec<u32>,
}

/// Parse a human duration string (`0s`, `30m`, `2h`, `1d`, `7d`, or raw integer seconds).
///
/// ```
/// use vibe_wt::ops_remove::parse_duration_secs;
///
/// assert_eq!(parse_duration_secs("0s").unwrap(), 0);
/// assert_eq!(parse_duration_secs("15m").unwrap(), 900);
/// assert_eq!(parse_duration_secs("2h").unwrap(), 7200);
/// assert_eq!(parse_duration_secs("1d").unwrap(), 86400);
/// assert_eq!(parse_duration_secs("42").unwrap(), 42);
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn parse_duration_secs(raw: &str) -> WtResult<u64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(WtError::InvalidInput {
            field: "min-age".to_owned(),
            reason: "duration must not be empty".to_owned(),
        });
    }
    let (num_str, mult) = if let Some(s) = trimmed.strip_suffix('s') {
        (s, 1u64)
    } else if let Some(s) = trimmed.strip_suffix('m') {
        (s, 60u64)
    } else if let Some(s) = trimmed.strip_suffix('h') {
        (s, 3_600u64)
    } else if let Some(s) = trimmed.strip_suffix('d') {
        (s, 86_400u64)
    } else if let Some(s) = trimmed.strip_suffix('w') {
        (s, 604_800u64)
    } else {
        (trimmed, 1u64)
    };
    let val = num_str.parse::<u64>().map_err(|_| WtError::InvalidInput {
        field: "min-age".to_owned(),
        reason: format!(
            "invalid duration `{raw}`; expected e.g. `0s`, `30m`, `2h`, `1d`, or seconds"
        ),
    })?;
    Ok(val.saturating_mul(mult))
}

/// Prune integrated non-primary worktrees honoring `--min-age`, `--dry-run`, and
/// all 6 unconditional safety gates, plus reclaim orphaned `VWT_SLOT` allocations.
///
/// ```
/// use std::process::Command;
/// use vibe_wt::env::WtEnv;
/// use vibe_wt::ops_remove::{PruneOptions, run_prune};
///
/// let dir = tempfile::tempdir().unwrap();
/// assert!(Command::new("git").args(["init", "-q", "-b", "main"]).current_dir(dir.path()).status().unwrap().success());
/// assert!(Command::new("git").args(["config", "user.email", "t@example.com"]).current_dir(dir.path()).status().unwrap().success());
/// assert!(Command::new("git").args(["config", "user.name", "Tester"]).current_dir(dir.path()).status().unwrap().success());
/// assert!(Command::new("git").args(["commit", "--allow-empty", "-m", "init", "-q"]).current_dir(dir.path()).status().unwrap().success());
/// let report = run_prune(dir.path(), &WtEnv::empty(), &PruneOptions { dry_run: true, min_age_secs: 0, ..PruneOptions::default() }).unwrap();
/// assert!(report.candidates.is_empty());
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn run_prune(cwd: &Path, env: &WtEnv, opts: &PruneOptions) -> WtResult<PruneReport> {
    run_prune_observed(cwd, env, opts, None)
}

pub(crate) fn run_prune_observed(
    cwd: &Path,
    env: &WtEnv,
    opts: &PruneOptions,
    on_removed: Option<&OnRemoved>,
) -> WtResult<PruneReport> {
    if opts.dry_run {
        crate::git::audit::without_preview_writes(|| prune(cwd, env, opts, None))
    } else {
        prune(cwd, env, opts, on_removed)
    }
}

fn prune(
    cwd: &Path,
    env: &WtEnv,
    opts: &PruneOptions,
    on_removed: Option<&OnRemoved>,
) -> WtResult<PruneReport> {
    let repo = RepoContext::discover(cwd)?;
    let prefs = crate::config::load_user_prefs(env)?;
    let hgc = crate::ops_journal::gc_expired_history(&repo, prefs.undo_history_secs, opts.dry_run)?;
    let cli_ov = CliConfigOverrides::default();
    let cfg = ResolvedConfig::load(&repo, repo.worktree_root.as_deref(), env, &cli_ov)?;
    let store = load_approvals(env)?;
    let approved = if opts.dry_run {
        ApprovedHookPlan::empty()
    } else {
        HookPlan::collect(
            &repo,
            repo.worktree_root.as_deref(),
            env,
            &cli_ov,
            &[HookPhase::PreRemove, HookPhase::PostRemove],
        )?
        .approve(&store, opts.yes, opts.is_tty)?
    };

    let default_branch = repo.default_branch_with_offline(env.offline)?.branch;
    let worktrees = repo.list_worktrees()?;
    let live_paths: Vec<PathBuf> = worktrees.iter().map(|w| w.path.clone()).collect();
    let allocator = SlotAllocator::new(&repo.git_common_dir, &repo.repo_name, cfg.port_stride);
    let reclaimed_orphan_slots = if opts.dry_run {
        Vec::new()
    } else {
        let reclaimed = allocator.reclaim_vanished_records(&live_paths)?;
        if let Some(notify) = on_removed {
            let missing: Vec<_> = reclaimed
                .iter()
                .filter(|r| {
                    !live_paths.contains(&r.path)
                        && fs::symlink_metadata(&r.path)
                            .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
                })
                .map(|r| r.path.clone())
                .collect();
            if !missing.is_empty() {
                notify(&repo.git_common_dir, &missing);
            }
        }
        reclaimed.into_iter().map(|r| r.slot).collect()
    };

    let mut report = PruneReport {
        expired_backup_refs_pruned: hgc.expired_backup_refs.len(),
        expired_journal_entries_pruned: hgc.expired_journal_entries,
        preserved_unknown_age_backup_refs: hgc.preserved_unknown_age_refs,
        failed_backup_ref_deletions: hgc.failed_backup_refs,
        dry_run: opts.dry_run,
        min_age_secs: opts.min_age_secs,
        candidates: Vec::new(),
        skipped: Vec::new(),
        reclaimed_orphan_slots,
    };

    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let store = crate::family::FamilyStore::new(&repo.git_common_dir);
    let family = if opts.dry_run {
        crate::family::overlay_live_inventory(&store)?
    } else {
        crate::family::reconcile(&store)?
    };
    let mut configured_hydrate_paths: Vec<String> =
        cfg.hydrate.iter().map(|r| r.path.clone()).collect();
    for path in &cfg.hydrate_cache_paths {
        if !configured_hydrate_paths.contains(path) {
            configured_hydrate_paths.push(path.clone());
        }
    }
    for wt in &worktrees {
        if is_main_worktree(&repo, &wt.path) {
            continue;
        }
        if crate::family::merge_target::nonleaf(&family, &wt.path)? {
            report.skipped.push(PruneSkipped {
                worktree_path: wt.path.clone(),
                branch: wt.branch.clone(),
                reason: "has living children".into(),
            });
            continue;
        }
        let Some(branch) = wt.branch.as_deref() else {
            report.skipped.push(PruneSkipped {
                worktree_path: wt.path.clone(),
                branch: None,
                reason: "detached HEAD".to_owned(),
            });
            continue;
        };
        if branch == default_branch {
            report.skipped.push(PruneSkipped {
                worktree_path: wt.path.clone(),
                branch: Some(branch.to_owned()),
                reason: "default branch".to_owned(),
            });
            continue;
        }
        if let Ok(admin) = verify_ownership_backlink(&repo, &wt.path)
            && is_locked_on_disk(&admin.wt_admin_dir)
        {
            report.skipped.push(PruneSkipped {
                worktree_path: wt.path.clone(),
                branch: Some(branch.to_owned()),
                reason: "locked on disk".to_owned(),
            });
            continue;
        }
        if find_nested_worktree(&wt.path, &worktrees).is_some() {
            report.skipped.push(PruneSkipped {
                worktree_path: wt.path.clone(),
                branch: Some(branch.to_owned()),
                reason: "contains nested worktree".to_owned(),
            });
            continue;
        }
        // Only a genuinely missing, prunable registration lacks a checkout to inspect.
        let vanished = wt.is_prunable
            && !wt.is_locked
            && fs::symlink_metadata(&wt.path)
                .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound);
        if !vanished && !dirty_files_porcelain_z(&repo, &wt.path)?.is_empty() {
            report.skipped.push(PruneSkipped {
                worktree_path: wt.path.clone(),
                branch: Some(branch.to_owned()),
                reason: "dirty working tree".to_owned(),
            });
            continue;
        }
        if opts.min_age_secs > 0 {
            let age = worktree_age_secs(&repo, &wt.path, branch, now_secs);
            if age < opts.min_age_secs {
                report.skipped.push(PruneSkipped {
                    worktree_path: wt.path.clone(),
                    branch: Some(branch.to_owned()),
                    reason: format!("younger than min-age ({age}s < {}s)", opts.min_age_secs),
                });
                continue;
            }
        }

        let skipped = |reason| PruneSkipped {
            worktree_path: wt.path.clone(),
            branch: Some(branch.to_owned()),
            reason,
        };
        if !vanished {
            if let Some((rec, true)) =
                crate::lease::inspect_worktree_lease_readonly(&repo.git_common_dir, &wt.path)?
            {
                report.skipped.push(skipped(format!(
                    "leased by agent `{}` (pid {})",
                    rec.agent, rec.pid
                )));
                continue;
            }
            let hits = crate::borrow_guard::find_incoming_symlink_borrowers(
                &repo,
                std::slice::from_ref(&wt.path),
                &configured_hydrate_paths,
            )?;
            if !hits.is_empty() {
                let summary = hits
                    .iter()
                    .map(|h| {
                        let label = h.borrower_branch.as_deref().unwrap_or_else(|| {
                            h.borrower_worktree.to_str().unwrap_or("<worktree>")
                        });
                        let rel = h
                            .resolved_target
                            .strip_prefix(&h.donor_worktree)
                            .unwrap_or(&h.resolved_target);
                        format!(
                            "{label}:{} -> {branch}:{}",
                            h.borrower_rel_path.display(),
                            rel.display()
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                report
                    .skipped
                    .push(skipped(format!("borrowed via symlink ({summary})")));
                continue;
            }
        }
        let effective_target = crate::family::merge_target::omitted_in_doc(
            &repo,
            &family,
            &wt.path,
            &default_branch,
            true,
        )
        .unwrap_or_else(|_| default_branch.clone());
        let integration = check_branch_integration(&repo, branch, &effective_target)?;
        let Some(reason) = integration.reason else {
            report.skipped.push(PruneSkipped {
                worktree_path: wt.path.clone(),
                branch: Some(branch.to_owned()),
                reason: if effective_target == default_branch {
                    "not integrated into default branch".to_owned()
                } else {
                    format!("not integrated into parent branch `{effective_target}`")
                },
            });
            continue;
        };

        let reclaimed_slot = if opts.dry_run {
            None
        } else if vanished {
            // Forget exactly this Git backlink, retaining its branch. Do not remove
            // anything if a directory has appeared since eligibility was checked.
            if !fs::symlink_metadata(&wt.path)
                .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
            {
                return Err(WtError::InvalidInput {
                    field: "prune".into(),
                    reason: "missing worktree changed during prune".into(),
                });
            }
            let path = wt.path.to_str().ok_or_else(|| WtError::InvalidInput {
                field: "worktree path".into(),
                reason: "not UTF-8".into(),
            })?;
            repo.git_checked(&repo.git_common_dir, &["worktree", "remove", "--", path])?;
            if let Some(notify) = on_removed {
                notify(&repo.git_common_dir, std::slice::from_ref(&wt.path));
            }
            None
        } else {
            let rm_opts = RemoveOptions {
                reparent: false,
                recursive: false,
                target: Some(branch.to_owned()),
                force: false,
                force_delete: false,
                keep_branch: false,
                foreground: opts.foreground,
                no_cd: false,
                yes: opts.yes,
                is_tty: opts.is_tty,
            };
            match crate::family::remove_exec::run(
                &repo, cwd, env, &cfg, wt, &rm_opts, &approved, None, on_removed,
            ) {
                Ok(removed) => removed.reclaimed_slot,
                Err(WtError::WorktreeLeased { agent, pid, .. }) => {
                    report
                        .skipped
                        .push(skipped(format!("leased by agent `{agent}` (pid {pid})")));
                    continue;
                }
                Err(WtError::IncomingSymlinkBorrowers { borrowers, .. }) => {
                    report
                        .skipped
                        .push(skipped(format!("borrowed via symlink ({borrowers})")));
                    continue;
                }
                Err(e) => return Err(e),
            }
        };
        report.candidates.push(PruneCandidate {
            worktree_path: wt.path.clone(),
            branch: branch.to_owned(),
            integration: reason,
            removed: !opts.dry_run,
            reclaimed_slot,
        });
    }

    Ok(report)
}

fn worktree_age_secs(repo: &RepoContext, wt_path: &Path, branch: &str, now_secs: u64) -> u64 {
    let mut newest_ts = 0u64;
    if let Ok(meta) = fs::metadata(wt_path.join(".git"))
        && let Ok(mtime) = meta.modified()
        && let Ok(dur) = mtime.duration_since(UNIX_EPOCH)
    {
        newest_ts = newest_ts.max(dur.as_secs());
    }
    let common = repo.git_common_dir.to_string_lossy().into_owned();
    if let Ok(out) = repo.git(
        &repo.git_common_dir,
        &[
            "--git-dir",
            &common,
            "log",
            "-1",
            "--format=%ct",
            "--end-of-options",
            branch,
        ],
    ) && out.success
        && let Ok(ts) = out.stdout_trimmed().parse::<u64>()
    {
        newest_ts = newest_ts.max(ts);
    }
    now_secs.saturating_sub(newest_ts)
}

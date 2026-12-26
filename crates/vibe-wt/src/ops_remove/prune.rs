#![deny(unsafe_code)]
//! Integrated-branch worktree pruning (`vwt prune`) with `--min-age` guard and
//! orphaned `VWT_SLOT` reclamation.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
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
use crate::ops_remove::{OnRemoved, load_approvals};
use crate::slots::SlotAllocator;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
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
    pub dry_run: bool,
    /// Minimum age in seconds before an integrated worktree becomes eligible for pruning.
    pub min_age_secs: u64,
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
///     reclaimed_slot: None,planned_resources:vec![],undo_id:None,
/// };
/// assert_eq!(cand.branch, "old");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct PruneCandidate {
    #[serde(default)]
    pub planned_resources: Vec<crate::hooks::resources::PlannedResourceCommand>,
    pub undo_id: Option<String>,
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
///     expired_reason:None,remedy:None,reason: "younger than min-age".to_owned(),
/// };
/// assert_eq!(skip.reason, "younger than min-age");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct PruneSkipped {
    pub expired_reason: Option<String>,
    pub remedy: Option<String>,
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
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct PruneReport {
    #[serde(default)]
    pub dead_agent_leases_reaped: usize,
    #[serde(default)]
    pub slept: Vec<PathBuf>,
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
        crate::git::audit::without_preview_writes(|| prune(cwd, env, opts, None, &[]))
    } else {
        prune(cwd, env, opts, on_removed, &[])
    }
}

pub(crate) fn prune(
    cwd: &Path,
    env: &WtEnv,
    opts: &PruneOptions,
    on_removed: Option<&OnRemoved>,
    excluded: &[PathBuf],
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
        ..Default::default()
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
        use super::prune_lifecycle as life;
        if excluded.contains(&wt.path) {
            continue;
        }
        let identity = crate::ops_trash::dir_identity_nofollow(&wt.path).ok();
        if !opts.dry_run
            && matches!(
                crate::lease::inspect_worktree_lease_readonly(&repo.git_common_dir, &wt.path)?,
                Some((_, false))
            )
            && crate::lease::reap_dead_lease_if_unlocked(&repo.git_common_dir, &wt.path)?
        {
            report.dead_agent_leases_reaped += 1;
        }
        let vanished = wt.is_prunable
            && !wt.is_locked
            && fs::symlink_metadata(&wt.path)
                .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound);
        let effective_target = crate::family::merge_target::omitted_in_doc(
            &repo,
            &family,
            &wt.path,
            &default_branch,
            true,
        )
        .unwrap_or_else(|_| default_branch.clone());
        let eval = life::evaluate(&repo, env, wt, &effective_target, now_secs)?;
        let skipped = |reason: String| life::skip(&repo, wt, &eval, reason, None);
        if crate::family::merge_target::nonleaf(&family, &wt.path)? {
            report.skipped.push(skipped("has living children".into()));
            continue;
        }
        let Some(branch) = wt.branch.as_deref() else {
            report.skipped.push(skipped("detached HEAD".into()));
            continue;
        };
        if branch == default_branch {
            report.skipped.push(skipped("default branch".into()));
            continue;
        }
        if wt.is_locked
            || verify_ownership_backlink(&repo, &wt.path)
                .is_ok_and(|a| is_locked_on_disk(&a.wt_admin_dir))
        {
            report.skipped.push(skipped("locked on disk".into()));
            continue;
        }
        if let Some(nested) = find_nested_worktree(&wt.path, &worktrees) {
            report.skipped.push(life::skip(
                &repo,
                wt,
                &eval,
                "contains nested worktree".into(),
                Some(&nested),
            ));
            continue;
        }
        if !vanished {
            match dirty_files_porcelain_z(&repo, &wt.path) {
                Ok(v) if v.is_empty() => {}
                r => {
                    report.skipped.push(skipped(
                        if r.is_err() {
                            "cannot inspect working tree status"
                        } else {
                            "dirty working tree"
                        }
                        .into(),
                    ));
                    continue;
                }
            }
            if identity.is_none() {
                report
                    .skipped
                    .push(skipped("cannot verify worktree identity".into()));
                continue;
            }
            if let Some((rec, true)) =
                crate::lease::inspect_worktree_lease_readonly(&repo.git_common_dir, &wt.path)?
            {
                report.skipped.push(skipped(format!(
                    "leased by agent `{}` (pid {})",
                    rec.agent, rec.pid
                )));
                continue;
            }
            if (!life::eligible(&eval)
                || opts.min_age_secs > 0
                    && life::age_applies(&eval)
                    && life::worktree_age_secs(&repo, &wt.path, branch, now_secs)
                        < opts.min_age_secs)
                && let Some(threshold) = prefs.lifetime_sleep_after_secs
                && life::sleep(&repo, cwd, env, wt, opts, threshold, now_secs)
            {
                report.slept.push(wt.path.clone())
            }
            if !life::eligible(&eval) {
                report.skipped.push(skipped("lifetime not expired".into()));
                continue;
            }
        }
        if life::age_applies(&eval) && opts.min_age_secs > 0 {
            let age = life::worktree_age_secs(&repo, &wt.path, branch, now_secs);
            if age < opts.min_age_secs {
                report.skipped.push(skipped(format!(
                    "younger than min-age ({age}s < {}s)",
                    opts.min_age_secs
                )));
                continue;
            }
        }
        if !vanished {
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
                report.skipped.push(life::skip(
                    &repo,
                    wt,
                    &eval,
                    format!("borrowed via symlink ({summary})"),
                    Some(&hits[0].borrower_worktree),
                ));
                continue;
            }
        }
        let integration = check_branch_integration(&repo, branch, &effective_target)?;
        let Some(reason) = integration.reason else {
            report
                .skipped
                .push(skipped(if effective_target == default_branch {
                    "not integrated into default branch".to_owned()
                } else {
                    format!("not integrated into parent branch `{effective_target}`")
                }));
            continue;
        };
        if !vanished
            && let Some(reason) = life::cleanup_hold(
                env,
                &repo,
                wt,
                &effective_target,
                now_secs,
                opts.min_age_secs,
            )
        {
            report.skipped.push(skipped(reason));
            continue;
        }
        let mut undo_id = None;
        let planned_resources = if vanished {
            vec![]
        } else {
            life::preview_down(&repo, env, &wt.path, branch, &effective_target)?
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
            let mut rm_opts = life::remove_options(opts, branch);
            rm_opts.keep_branch = !integration.commits_reachable();
            let _lease = match crate::lease::acquire_mutation_lease_guard(
                &repo.git_common_dir,
                &wt.path,
                "retry prune",
            ) {
                Ok(l) => l,
                Err(WtError::WorktreeLeased { agent, pid, .. }) => {
                    report
                        .skipped
                        .push(skipped(format!("leased by agent `{agent}` (pid {pid})")));
                    continue;
                }
                Err(e) => {
                    report.skipped.push(skipped(e.to_string()));
                    continue;
                }
            };
            if !life::still_eligible(
                &repo,
                env,
                wt,
                identity,
                &effective_target,
                &default_branch,
                opts.min_age_secs,
            )? {
                report
                    .skipped
                    .push(skipped("worktree or lifetime changed".into()));
                continue;
            }
            match crate::family::remove_exec::run(
                &repo, cwd, env, &cfg, wt, &rm_opts, &approved, None, &wt.path, on_removed,
            ) {
                Ok(removed) => {
                    undo_id = removed.undo_id;
                    removed.reclaimed_slot
                }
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
        if !excluded.is_empty()
            && let Some(id) = &undo_id
        {
            eprintln!(
                "Pruned {branch} at {}; undo: vwt undo {id}",
                wt.path.display()
            )
        }
        report.candidates.push(PruneCandidate {
            planned_resources,
            undo_id,
            worktree_path: wt.path.clone(),
            branch: branch.to_owned(),
            integration: reason,
            removed: !opts.dry_run,
            reclaimed_slot,
        });
    }

    Ok(report)
}

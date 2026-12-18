//! Safe local target-branch merge (`vwt merge`) with CAS advance and rollback.
//!
//! Pre-flight checks:
//! - No git operation in progress (`MERGE_HEAD`, rebase, cherry-pick, revert, bisect).
//! - No unmerged index entries (`git diff-files --name-only --diff-filter=U -z`).
//! - Clean working tree (or `--squash` which first records `refs/vwt/backup/<branch>`).
//! - Local target branch is not stale behind its upstream tracking ref.
//!
//! Target advance:
//! - Checks target worktree for dirty files overlapping the merge diff.
//! - Atomically advances `refs/heads/<target>` via compare-and-swap (`git update-ref`).
//! - Syncs a checked-out target worktree via `git -c submodule.recurse=false read-tree -m -u`,
//!   rolling back `refs/heads/<target>` via CAS if syncing fails.
//! - Preserves the source worktree under all 6 safety conditions (`--keep`,
//!   `on_target`, `primary`, `locked`, `nested`, `default_branch`).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::config::{ApprovalsStore, CliConfigOverrides, ResolvedConfig};
use crate::env::WtEnv;
use crate::error::{WtError, WtResult};
use crate::git::integration::resolve_effective_target;
use crate::git::{RepoContext, WorktreeInfo, canonicalize_with_parents, validate_branch_name};
use crate::hooks::{HookContext, HookPhase, HookPlan};
use crate::ops_remove::gates::{
    create_backup_commit, dirty_files_porcelain_z, find_nested_worktree, git_operation_in_progress,
    is_locked_on_disk, is_main_worktree, resolve_worktree_git_dir, verify_ownership_backlink,
};
use crate::ops_remove::{RemoveOptions, remove_worktree_from_merge};
mod squash_rebase;
pub(crate) use squash_rebase::{borrower_reason, validate_message};
pub(crate) use squash_rebase::{
    check_preserve_conditions, check_target_worktree_non_overlapping, is_ancestor,
    resolve_ref_commit,
};
mod deferred_branch;
pub(crate) mod place_fate;
pub mod target_resolve;
pub use deferred_branch::{MergeBranchOptions, run_merge_branch};
pub use place_fate::{MergeBatchItem, MergeBatchItemResult, MergeBatchReport, run_merge_batch};
pub use target_resolve::{
    MergeOptions, MergeReport, MergeTargetChoice, resolve_merge_target_choice,
};
/// Merge the current worktree branch into its local target branch using CAS
/// `update-ref` and safe `read-tree -m -u` target worktree syncing.
///
/// ```
/// use std::process::Command;
/// use vibe_wt::env::WtEnv;
/// use vibe_wt::ops_merge::{MergeOptions, run_merge};
///
/// let dir = tempfile::tempdir().unwrap();
/// assert!(Command::new("git").args(["init", "-q", "-b", "main"]).current_dir(dir.path()).status().unwrap().success());
/// assert!(Command::new("git").args(["config", "user.email", "t@example.com"]).current_dir(dir.path()).status().unwrap().success());
/// assert!(Command::new("git").args(["config", "user.name", "Tester"]).current_dir(dir.path()).status().unwrap().success());
/// assert!(Command::new("git").args(["commit", "--allow-empty", "-m", "init", "-q"]).current_dir(dir.path()).status().unwrap().success());
/// let report = run_merge(dir.path(), &WtEnv::empty(), &MergeOptions::default()).unwrap();
/// assert!(!report.worktree_removed);
/// assert!(report.preserved_reason.is_some());
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn run_merge(cwd: &Path, env: &WtEnv, opts: &MergeOptions) -> WtResult<MergeReport> {
    run_merge_with_purge(cwd, env, opts, false)
}
/// Select immediate disposal instead of the configured retention period.
/// ```
/// let _ = vibe_wt::ops_merge::run_merge_with_purge;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn run_merge_with_purge(
    cwd: &Path,
    env: &WtEnv,
    opts: &MergeOptions,
    purge_now: bool,
) -> WtResult<MergeReport> {
    validate_message(opts)?;
    let repo = RepoContext::discover(cwd)?;
    let source_wt = repo
        .worktree_root
        .clone()
        .ok_or_else(|| WtError::MergePrecondition {
            reason: "`vwt merge` must be run from inside a checked-out worktree".to_owned(),
        })?;
    let canon_source = canonicalize_with_parents(&source_wt);

    let cli_ov = CliConfigOverrides::default();
    let cfg = ResolvedConfig::load(&repo, Some(&canon_source), env, &cli_ov)?;
    let store = load_approvals(env)?;
    let approved = HookPlan::collect(
        &repo,
        Some(&canon_source),
        env,
        &cli_ov,
        &[
            HookPhase::PreMerge,
            HookPhase::PostMerge,
            HookPhase::PreRemove,
            HookPhase::PostRemove,
        ],
    )?
    .approve(&store, opts.yes, opts.is_tty)?;

    let default_branch = repo.default_branch_with_offline(env.offline)?.branch;
    let worktrees = repo.list_worktrees()?;
    let source_info = worktrees
        .iter()
        .find(|w| w.path == canon_source)
        .cloned()
        .ok_or_else(|| WtError::WorktreeNotFound {
            query: canon_source.display().to_string(),
        })?;
    let source_branch = source_info
        .branch
        .clone()
        .ok_or_else(|| WtError::MergePrecondition {
            reason: "cannot merge from a detached HEAD worktree".to_owned(),
        })?;

    let doc = crate::family::overlay_live_inventory(&crate::family::FamilyStore::new(
        &repo.git_common_dir,
    ))?;
    let target_branch = target_resolve::chosen(resolve_merge_target_choice(
        &repo,
        &doc,
        &canon_source,
        &source_branch,
        opts.target.as_deref(),
        &default_branch,
    )?)?;
    let remote_notice = target_resolve::remote_still_exists_notice(&doc, &source_branch);
    let (_source_lease, target_lease, tp) = squash_rebase::lock_merge(
        &repo,
        env,
        &worktrees,
        &canon_source,
        &source_branch,
        &target_branch,
    )?;
    let revalidate =
        || squash_rebase::revalidate(&repo, &canon_source, &source_branch, &target_branch, &tp);
    revalidate()?;
    if opts.target.is_none()
        && crate::family::merge_target::omitted(&repo, &canon_source, &default_branch)?
            != target_branch
    {
        return Err(WtError::MergePrecondition {
            reason: "family target changed while acquiring lease; retry".into(),
        });
    }
    let (slot, port_offset) =
        crate::ops_remove::unmerged::resolve_slot_for_hooks(&repo, &cfg, &canon_source)?;
    // Pre-flight 1: No git operation in progress
    let wt_git_dir = resolve_worktree_git_dir(&repo, &canon_source)?;
    if let Some(op) = git_operation_in_progress(&wt_git_dir) {
        return Err(WtError::MergePrecondition {
            reason: format!("git `{op}` operation is already in progress in worktree"),
        });
    }

    // Pre-flight 2: No unmerged paths
    let unmerged = repo.git(
        &canon_source,
        &["diff-files", "--name-only", "--diff-filter=U", "-z"],
    )?;
    if !unmerged.success {
        return Err(WtError::Git {
            args: "diff-files --name-only --diff-filter=U -z".to_owned(),
            stderr: String::from_utf8_lossy(&unmerged.stderr).trim().to_owned(),
            code: unmerged.status_code,
        });
    }
    if !unmerged.stdout.is_empty() {
        return Err(WtError::MergePrecondition {
            reason: "worktree contains unmerged conflict paths".to_owned(),
        });
    }

    // Pre-flight 3: Clean tree unless --squash
    let dirty = target_resolve::filter_dirty_excluding_carried_untracked(
        &repo,
        &canon_source,
        &opts.carry_paths,
    )?;
    if !dirty.is_empty() && !opts.squash {
        let preview: String = dirty.iter().take(5).cloned().collect::<Vec<_>>().join(", ");
        return Err(WtError::DirtyWorktree {
            path: canon_source,
            detail: format!(
                "{} path{}: {preview}",
                dirty.len(),
                if dirty.len() == 1 { "" } else { "s" }
            ),
        });
    }

    // Pre-flight 4: Local target exists & is not stale behind upstream
    let local_target_ref = format!("refs/heads/{target_branch}");
    let old_target_oid = resolve_ref_commit(&repo, &local_target_ref)?.ok_or_else(|| {
        WtError::MergePrecondition {
            reason: format!("local target branch `{target_branch}` does not exist"),
        }
    })?;
    if opts
        .expected_target_oid
        .as_ref()
        .is_some_and(|pin| pin != &old_target_oid)
    {
        return Err(WtError::MergePrecondition {
            reason: format!("target OID changed for {target_branch}; observed {old_target_oid}"),
        });
    }
    let (effective_ref, effective_oid) = resolve_effective_target(&repo, &target_branch)?;
    if effective_ref != local_target_ref && effective_oid != old_target_oid {
        return Err(WtError::MergePrecondition {
            reason: format!(
                "local target branch `{target_branch}` ({old_target_oid}) is behind upstream `{effective_ref}` ({effective_oid}); fast-forward target first"
            ),
        });
    }

    let hook_ctx = HookContext {
        repo: repo.repo_name.clone(),
        repo_root: repo.repo_root.clone(),
        worktree_path: canon_source.clone(),
        branch: source_branch.clone(),
        target_branch: Some(target_branch.clone()),
        slot,
        port_offset,
    };
    let preservation = || -> WtResult<Option<String>> {
        let family =
            crate::family::reconcile(&crate::family::FamilyStore::new(&repo.git_common_dir))?;
        let mut preserved_reason = if crate::family::merge_target::nonleaf(&family, &canon_source)?
        {
            Some("merged; source worktree retained (has living children)".to_owned())
        } else {
            check_preserve_conditions(
                &repo,
                &canon_source,
                &source_branch,
                &target_branch,
                &default_branch,
                &worktrees,
                opts.keep,
            )
        };

        if preserved_reason.is_none() {
            preserved_reason = borrower_reason(&repo, &canon_source, &cfg)?;
        }
        Ok(preserved_reason)
    };
    let latched_preserved_reason = preservation()?;
    let merge_down_plan = if latched_preserved_reason.is_none() {
        Some(crate::ops_remove::prune_lifecycle::approve_down(
            &repo,
            env,
            &cfg,
            &hook_ctx,
            opts.yes,
            opts.is_tty,
        )?)
    } else {
        None
    };
    approved.run_phase(HookPhase::PreMerge, &hook_ctx)?;
    revalidate()?;

    crate::family::merge_target::verify_oid(
        &repo,
        &target_branch,
        opts.expected_target_oid.as_deref(),
    )?;
    // Record backup ref before --squash mutates commits/working tree.
    let _backup_gc_guard =
        crate::ops_journal::writers::InFlightBackupScope::enter(&repo.git_common_dir)?;
    let source_before_oid = repo.git_checked(&canon_source, &["rev-parse", "--verify", "HEAD"])?;
    let mut target_backup = None;
    let mut removed = vec![];
    let backup_ref = if opts.squash {
        let ref_name = create_backup_commit(
            &repo,
            &canon_source,
            &source_branch,
            &format!("vwt backup before squash merge of `{source_branch}` into `{target_branch}`"),
        )?;
        Some(ref_name)
    } else if opts.rebase {
        Some(
            crate::ops_journal::backup_refs::create_unified_backup_ref_at_common(
                &repo.git_common_dir,
                &source_branch,
                &source_before_oid,
            )?,
        )
    } else {
        None
    };

    let carry_target = worktrees
        .iter()
        .find(|w| w.branch.as_deref() == Some(&target_branch))
        .map(|w| w.path.as_path());
    if !opts.carry_paths.is_empty() {
        let dest = carry_target
            .ok_or_else(|| target_resolve::pre("carry requires a checked-out target worktree"))?;
        place_fate::validate_paths(&canon_source, Some(dest), &opts.carry_paths)?;
    }

    squash_rebase::execute_squash_and_rebase(
        &repo,
        &canon_source,
        &source_branch,
        &target_branch,
        &old_target_oid,
        opts,
        env,
    )?;
    let source_after_oid = repo.git_checked(&canon_source, &["rev-parse", "HEAD"])?;
    let no_changes = is_ancestor(&repo, &source_after_oid, &old_target_oid)?;
    let new_target_oid = if no_changes {
        old_target_oid.clone()
    } else {
        source_after_oid.clone()
    };
    let (integrated, remaining) = place_fate::partition(
        &repo,
        &canon_source,
        &source_branch,
        &target_branch,
        &new_target_oid,
    )?;
    let mut target_worktree_synced = None;

    if source_branch != target_branch && new_target_oid != old_target_oid {
        if !is_ancestor(&repo, &old_target_oid, &new_target_oid)? {
            return Err(WtError::MergePrecondition {
                reason: format!(
                    "branch `{source_branch}` is not fast-forwardable onto `{target_branch}`; re-run with `--rebase`"
                ),
            });
        }

        let target_wt = worktrees.iter().find(|w| {
            w.branch.as_deref() == Some(target_branch.as_str()) && w.path != canon_source
        });

        // Non-overlapping dirty file check on checked-out target worktree.
        if let Some(twt) = target_wt {
            check_target_worktree_non_overlapping(
                &repo,
                &twt.path,
                &old_target_oid,
                &new_target_oid,
            )?;
        }

        target_backup = Some(
            crate::ops_journal::backup_refs::create_unified_backup_ref_at_common(
                &repo.git_common_dir,
                &target_branch,
                &old_target_oid,
            )?,
        );
        if let Some(twt) = target_wt {
            squash_rebase::before_merge(&repo, &twt.path, env);
        }
        // Atomic CAS ref advance: update-ref refs/heads/<target> <new> <old>
        let common = repo.git_common_dir.to_string_lossy().into_owned();
        repo.git_checked(
            &repo.git_common_dir,
            &[
                "--git-dir",
                &common,
                "update-ref",
                &local_target_ref,
                &new_target_oid,
                &old_target_oid,
            ],
        )?;

        // Sync target worktree via `git -c submodule.recurse=false read-tree -m -u`,
        // rolling back via CAS if syncing fails.
        if let Some(twt) = target_wt {
            let sync_out = repo.git(
                &twt.path,
                &[
                    "-c",
                    "submodule.recurse=false",
                    "read-tree",
                    "-m",
                    "-u",
                    &old_target_oid,
                    &new_target_oid,
                ],
            )?;
            if !sync_out.success {
                let rollback = repo.git(
                    &repo.git_common_dir,
                    &[
                        "--git-dir",
                        &common,
                        "update-ref",
                        &local_target_ref,
                        &old_target_oid,
                        &new_target_oid,
                    ],
                )?;
                return Err(WtError::TargetSyncFailed {
                    target: target_branch,
                    old_oid: old_target_oid,
                    rollback_ok: rollback.success,
                    detail: String::from_utf8_lossy(&sync_out.stderr).trim().to_owned(),
                });
            }
            target_worktree_synced = Some(twt.path.clone());
        }
    }

    // Evaluate all 6 worktree preservation conditions.
    let mut preserved_reason = match latched_preserved_reason {
        Some(reason) => Some(reason),
        None => preservation()?,
    };
    let mut extra = crate::ops_journal::MergeUndoExtra::default();
    let carried_outside_git = place_fate::carry(
        &repo,
        &canon_source,
        carry_target,
        &opts.carry_paths,
        &mut extra,
    )?;
    if !carried_outside_git.is_empty() {
        target_worktree_synced = carry_target.map(Path::to_path_buf);
    }
    let mut also_deleted_branches = vec![];
    for (branch, oid) in integrated {
        extra
            .extra_deleted_branches
            .push(place_fate::delete_branch(&repo, &branch, &oid)?);
        also_deleted_branches.push(branch);
    }
    if !remaining.is_empty() && !opts.keep {
        drop(_source_lease);
        place_fate::switch_retained(
            &repo,
            env,
            &canon_source,
            &source_branch,
            &remaining[0],
            opts,
        )?;
        extra.extra_deleted_branches.push(place_fate::delete_branch(
            &repo,
            &source_branch,
            &source_after_oid,
        )?);
        extra.switched_to_branch = Some(remaining[0].clone());
        preserved_reason = Some(format!(
            "merged; source worktree retained (remaining unmerged branch: {}); switched to {}",
            remaining.join(", "),
            remaining[0]
        ));
    }
    let post = || approved.run_phase(HookPhase::PostMerge, &hook_ctx);
    if preserved_reason.is_none() {
        crate::hooks::with_scheduling(None, true, post)?;
    } else {
        post()?;
    }
    // Keep sibling syncs serialized through the family revision update during cleanup.
    let (mut removed_trash_id, mut retain_until_epoch_secs) = (None, None);
    let mut preserved_outside_git = Vec::new();
    let mut purged_immediately = false;
    let worktree_removed = if preserved_reason.is_none() {
        if !opts.carry_paths.is_empty() {
            let dirty = target_resolve::filter_dirty_excluding_carried_untracked(
                &repo,
                &canon_source,
                &opts.carry_paths,
            )?;
            if !dirty.is_empty() {
                return Err(WtError::DirtyWorktree {
                    path: canon_source.clone(),
                    detail: dirty.join(", "),
                });
            }
        }
        let rm_opts = RemoveOptions {
            reparent: false,
            recursive: false,
            target: Some(source_branch.clone()),
            force: !opts.carry_paths.is_empty(),
            force_delete: false,
            keep_branch: false,
            foreground: opts.foreground,
            no_cd: false,
            yes: opts.yes,
            is_tty: opts.is_tty,
        };
        match remove_worktree_from_merge(
            &repo,
            cwd,
            env,
            &cfg,
            &source_info,
            &rm_opts,
            &approved,
            purge_now,
            &canon_source,
            merge_down_plan.as_slice(),
        ) {
            Ok(r) => {
                removed = r.removed_nodes;
                removed_trash_id = r.trash_id;
                retain_until_epoch_secs = r.retain_until_epoch_secs;
                preserved_outside_git = r.preserved_outside_git;
                purged_immediately = r.purged_immediately;
                true
            }
            Err(WtError::IncomingSymlinkBorrowers { borrowers, .. }) => {
                preserved_reason = Some(format!(
                    "merged; source worktree retained (borrowed via symlink: {borrowers})"
                ));
                false
            }
            Err(e) => return Err(e),
        }
    } else {
        false
    };

    let changed = new_target_oid != old_target_oid
        || source_before_oid != source_after_oid
        || worktree_removed
        || !extra.extra_deleted_branches.is_empty()
        || !extra.carried_files.is_empty();
    let mut report = MergeReport {
        no_changes,
        also_deleted_branches,
        switched_to_branch: extra.switched_to_branch.clone(),
        carried_outside_git,
        remote_notice,
        group_id: opts.group_id.clone(),
        undo_id: None,
        removed_trash_id,
        retain_until_epoch_secs,
        preserved_outside_git,
        purged_immediately,
        source_branch,
        target_branch,
        old_target_oid,
        new_target_oid,
        rebased: opts.rebase,
        squashed: opts.squash,
        backup_ref,
        target_worktree_synced,
        worktree_removed,
        preserved_reason,
    };
    if changed {
        report.undo_id = Some(crate::ops_journal::writers::record_merge_journal(
            &repo.git_common_dir,
            &report,
            canon_source,
            source_before_oid,
            source_after_oid,
            target_backup,
            &removed,
            extra,
        )?);
    }
    drop(target_lease);
    Ok(report)
}

fn load_approvals(env: &WtEnv) -> WtResult<ApprovalsStore> {
    match env.approvals_path() {
        Some(path) => ApprovalsStore::load(&path),
        None => Ok(ApprovalsStore::default()),
    }
}

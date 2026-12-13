//! Safe local target-branch merge (`vwt merge`) with CAS advance and rollback.
//!
//! Pre-flight checks:
//! - No git operation in progress (`MERGE_HEAD`, rebase, cherry-pick, revert, bisect).
//! - No unmerged index entries (`git diff-files --name-only --diff-filter=U -z`).
//! - Clean working tree (or `--squash` which first records `refs/vwt-backup/<branch>`).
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

use serde::{Deserialize, Serialize};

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
use crate::ops_remove::{RemoveOptions, remove_worktree_with_plan};

/// Options controlling [`run_merge`].
///
/// ```
/// use vibe_wt::ops_merge::MergeOptions;
///
/// let opts = MergeOptions::default();
/// assert!(!opts.rebase);
/// assert!(!opts.squash);
/// assert!(!opts.keep);
/// ```
#[derive(Debug, Default, Clone, PartialEq, Eq)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct MergeOptions {
    /// Reject mutation if the local target no longer has this commit.
    pub expected_target_oid: Option<String>,
    /// Target branch name (defaults to repository default branch).
    pub target: Option<String>,
    /// Rebase the source branch onto target (`--no-update-refs`) before advancing.
    pub rebase: bool,
    /// Squash branch commits (and any dirty changes after recording `refs/vwt-backup/<branch>`).
    pub squash: bool,
    /// Commit message used when `--squash` creates a squashed commit.
    pub message: Option<String>,
    /// Keep the source worktree after merging (`--keep` / `--no-remove`).
    pub keep: bool,
    /// Drain staged trash synchronously when removing the merged worktree.
    pub foreground: bool,
    /// Ephemeral one-shot hook approval (`--yes`).
    pub yes: bool,
    /// Whether stdin/stderr are attached to an interactive TTY.
    pub is_tty: bool,
}

/// Structured result returned by [`run_merge`].
///
/// ```
/// use vibe_wt::ops_merge::MergeReport;
///
/// let report = MergeReport {
///     source_branch: "feat".to_owned(),
///     target_branch: "main".to_owned(),
///     old_target_oid: "aaa".to_owned(),
///     new_target_oid: "bbb".to_owned(),
///     rebased: false,
///     squashed: false,
///     backup_ref: None,
///     target_worktree_synced: None,
///     worktree_removed: true,
///     preserved_reason: None,
/// };
/// assert!(report.worktree_removed);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct MergeReport {
    /// Source branch merged into target.
    pub source_branch: String,
    /// Target branch advanced by CAS `update-ref`.
    pub target_branch: String,
    /// Commit OID of `target_branch` prior to advance.
    pub old_target_oid: String,
    /// New commit OID of `target_branch` after advance.
    pub new_target_oid: String,
    /// True if `--rebase` ran.
    pub rebased: bool,
    /// True if `--squash` ran.
    pub squashed: bool,
    /// `refs/vwt-backup/<branch>` created prior to `--squash`, if any.
    pub backup_ref: Option<String>,
    /// Path of the target worktree synced via `read-tree -m -u`, if checked out.
    pub target_worktree_synced: Option<PathBuf>,
    /// True if the merged source worktree was removed afterward.
    pub worktree_removed: bool,
    /// Reason the source worktree was preserved (one of the 6 safety conditions), if kept.
    pub preserved_reason: Option<String>,
}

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
    let target_branch = match opts.target.as_deref() {
        Some(t) => {
            validate_branch_name(t)?;
            t.to_owned()
        }
        None => crate::family::merge_target::omitted(&repo, &canon_source, &default_branch)?,
    };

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
    let dirty = dirty_files_porcelain_z(&repo, &canon_source)?;
    if !dirty.is_empty() && !opts.squash {
        let preview: String = dirty.iter().take(5).cloned().collect::<Vec<_>>().join(", ");
        return Err(WtError::DirtyWorktree {
            path: canon_source,
            detail: format!("{} path(s): {preview}", dirty.len()),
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
        slot: None,
        port_offset: None,
    };
    approved.run_phase(HookPhase::PreMerge, &hook_ctx)?;

    crate::family::merge_target::verify_oid(
        &repo,
        &target_branch,
        opts.expected_target_oid.as_deref(),
    )?;
    // Record backup ref before --squash mutates commits/working tree.
    let backup_ref = if opts.squash {
        let ref_name = create_backup_commit(
            &repo,
            &canon_source,
            &source_branch,
            &format!("vwt backup before squash merge of `{source_branch}` into `{target_branch}`"),
        )?;
        Some(ref_name)
    } else {
        None
    };

    if opts.rebase && source_branch != target_branch {
        // Rebase requires a clean tree; if --squash with dirty files, stage+commit first into temp commit.
        if opts.squash && !dirty.is_empty() {
            repo.git_checked(&canon_source, &["add", "-A"])?;
            repo.git_checked(
                &canon_source,
                &["commit", "-m", "vwt: pre-rebase squash snapshot"],
            )?;
        }
        repo.git_checked(
            &canon_source,
            &[
                "rebase",
                "--no-update-refs",
                "--end-of-options",
                &target_branch,
            ],
        )?;
    }

    if opts.squash && source_branch != target_branch {
        let head_oid = repo.git_checked(&canon_source, &["rev-parse", "HEAD"])?;
        if !is_ancestor(&repo, &old_target_oid, &head_oid)? {
            return Err(WtError::MergePrecondition {
                reason: format!(
                    "branch `{source_branch}` is not fast-forwardable onto `{target_branch}`; re-run with `--rebase`"
                ),
            });
        }
        if !dirty_files_porcelain_z(&repo, &canon_source)?.is_empty() {
            repo.git_checked(&canon_source, &["add", "-A"])?;
        }
        let tree_oid = repo.git_checked(&canon_source, &["write-tree"])?;
        let msg = opts
            .message
            .clone()
            .unwrap_or_else(|| format!("squash: merge {source_branch} into {target_branch}"));
        let squashed_oid = repo.git_checked(
            &canon_source,
            &["commit-tree", &tree_oid, "-p", &old_target_oid, "-m", &msg],
        )?;
        repo.git_checked(&canon_source, &["reset", "--hard", &squashed_oid])?;
    }

    let new_target_oid = repo.git_checked(&canon_source, &["rev-parse", "HEAD"])?;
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

    approved.run_phase(HookPhase::PostMerge, &hook_ctx)?;

    // Evaluate all 6 worktree preservation conditions.
    let family = crate::family::reconcile(&crate::family::FamilyStore::new(&repo.git_common_dir))?;
    let preserved_reason = if crate::family::merge_target::nonleaf(&family, &canon_source)? {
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

    let worktree_removed = if preserved_reason.is_none() {
        let rm_opts = RemoveOptions {
            reparent: false,
            recursive: false,
            target: Some(source_branch.clone()),
            force: false,
            force_delete: false,
            keep_branch: false,
            foreground: opts.foreground,
            no_cd: false,
            yes: opts.yes,
            is_tty: opts.is_tty,
        };
        remove_worktree_with_plan(&repo, cwd, env, &cfg, &source_info, &rm_opts, &approved)?;
        true
    } else {
        false
    };

    Ok(MergeReport {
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
    })
}

pub(crate) fn check_preserve_conditions(
    repo: &RepoContext,
    canon_source: &Path,
    source_branch: &str,
    target_branch: &str,
    default_branch: &str,
    worktrees: &[WorktreeInfo],
    keep_flag: bool,
) -> Option<String> {
    if keep_flag {
        return Some("preserved by --keep".to_owned());
    }
    if source_branch == target_branch {
        return Some("already on target branch".to_owned());
    }
    if is_main_worktree(repo, canon_source) {
        return Some("primary/main worktree".to_owned());
    }
    if let Ok(admin) = verify_ownership_backlink(repo, canon_source)
        && is_locked_on_disk(&admin.wt_admin_dir)
    {
        return Some("worktree is locked on disk".to_owned());
    }
    if find_nested_worktree(canon_source, worktrees).is_some() {
        return Some("contains nested worktree".to_owned());
    }
    if source_branch == default_branch {
        return Some("holds default branch".to_owned());
    }
    None
}

pub(crate) fn check_target_worktree_non_overlapping(
    repo: &RepoContext,
    target_wt: &Path,
    old_oid: &str,
    new_oid: &str,
) -> WtResult<()> {
    let target_dirty = dirty_files_porcelain_z(repo, target_wt)?;
    if target_dirty.is_empty() {
        return Ok(());
    }
    let common = repo.git_common_dir.to_string_lossy().into_owned();
    let diff_out = repo.git(
        &repo.git_common_dir,
        &[
            "--git-dir",
            &common,
            "diff",
            "--name-only",
            "-z",
            old_oid,
            new_oid,
        ],
    )?;
    if !diff_out.success {
        return Err(WtError::Git {
            args: format!("diff --name-only -z {old_oid} {new_oid}"),
            stderr: String::from_utf8_lossy(&diff_out.stderr).trim().to_owned(),
            code: diff_out.status_code,
        });
    }
    let changed: BTreeSet<String> = diff_out
        .stdout
        .split(|&b| b == 0)
        .filter(|s| !s.is_empty())
        .map(|s| String::from_utf8_lossy(s).into_owned())
        .collect();
    let overlaps: Vec<String> = target_dirty
        .into_iter()
        .filter(|p| changed.contains(p))
        .collect();
    if !overlaps.is_empty() {
        return Err(WtError::MergePrecondition {
            reason: format!(
                "target worktree `{}` has dirty files overlapping merge changes: {}",
                target_wt.display(),
                overlaps.join(", ")
            ),
        });
    }
    Ok(())
}

pub(crate) fn resolve_ref_commit(repo: &RepoContext, full_ref: &str) -> WtResult<Option<String>> {
    let common = repo.git_common_dir.to_string_lossy().into_owned();
    let spec = format!("{full_ref}^{{commit}}");
    let out = repo.git(
        &repo.git_common_dir,
        &[
            "--git-dir",
            &common,
            "rev-parse",
            "--verify",
            "--end-of-options",
            &spec,
        ],
    )?;
    if out.success {
        let oid = out.stdout_trimmed();
        if !oid.is_empty() {
            return Ok(Some(oid));
        }
    }
    Ok(None)
}

pub(crate) fn is_ancestor(repo: &RepoContext, ancestor: &str, descendant: &str) -> WtResult<bool> {
    let common = repo.git_common_dir.to_string_lossy().into_owned();
    let out = repo.git(
        &repo.git_common_dir,
        &[
            "--git-dir",
            &common,
            "merge-base",
            "--is-ancestor",
            ancestor,
            descendant,
        ],
    )?;
    Ok(out.success)
}

fn load_approvals(env: &WtEnv) -> WtResult<ApprovalsStore> {
    match env.approvals_path() {
        Some(path) => ApprovalsStore::load(&path),
        None => Ok(ApprovalsStore::default()),
    }
}

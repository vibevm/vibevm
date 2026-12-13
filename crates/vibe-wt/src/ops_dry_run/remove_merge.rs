specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::*;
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
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct RemoveDryRunReport {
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
    crate::git::audit::without_preview_writes(|| {
        let mut offline_env = env.clone();
        offline_env.offline = true;
        let env = &offline_env;
        let mut repo = RepoContext::discover(cwd)?;
        let cfg = config(&repo, env, None)?;

        repo.lock_scope = ScanScope::for_strict(controls.is_some_and(|c| c.strict_locks));
        let target = ops_remove::resolve_remove_target(&repo, cwd, opts.target.as_deref())?;
        let default = repo.default_branch_with_offline(true)?.branch;
        let doc = family::overlay_live_inventory(&family::FamilyStore::new(&repo.git_common_dir))?;
        let plan = family::remove_plan::Plan::build(&repo, &doc, &target, opts, controls, default)?;
        let gates = |wt: &WorktreeInfo| {
            ops_remove::check_all_six_gates(
                &repo,
                &canonicalize_with_parents(&wt.path),
                wt.branch.as_deref(),
                &plan.default,
                opts,
                false,
            )
        };
        let mut planned_worktrees = vec![];
        for item in &plan.items {
            item.verify(&repo, plan.pin.as_ref())?;
            gates(&item.wt)?;
            planned_worktrees.push(canonicalize_with_parents(&item.wt.path));
        }
        let (admin, _) = gates(&target)?;
        let path = canonicalize_with_parents(&target.path);
        let filtered = crate::git::worktree_has_active_clean_filter(&path)?;
        let dirty = dirty_files_porcelain_z(&repo, &path)?;
        let mut would_terminate_holders = vec![];
        if !opts.recursive
            && let Some(c) = controls
        {
            let ends = &[(path.as_path(), admin.wt_admin_dir.as_path())];
            if !c.kill_holders {
                require(ends, c.wait, repo.lock_scope)?;
            } else {
                if !opts.yes && !opts.is_tty {
                    return Err(refused(
                        &path,
                        "--kill-holders requires --yes in plain/non-interactive mode",
                    ));
                }
                let r = inspect_scoped(ends, c.wait, repo.lock_scope)?;
                if !r.clear()
                    && (r.coverage != Coverage::CompleteForProbe
                        || !r.hard_blockers.is_empty()
                        || r.holders.iter().any(|h| h.protected))
                {
                    return Err(refused(&path, "cannot safely clear holders"));
                }
                would_terminate_holders = r.holders.iter().map(|h| h.pid).collect();
            }
        }
        let branch = target.branch;
        let would_create_backup_ref = ((!dirty.is_empty() || filtered) && opts.force)
            .then(|| backup(branch.as_deref().unwrap_or("detached")));
        let planned_set: std::collections::BTreeSet<_> = planned_worktrees.iter().collect();
        let would_delete_branch = if let Some(b) = branch.as_deref().filter(|_| !opts.keep_branch) {
            let occupied = repo.list_worktrees()?.iter().any(|w| {
                !planned_set.contains(&canonicalize_with_parents(&w.path))
                    && w.branch.as_deref() == Some(b)
            });
            if plan.pin.is_some() {
                plan.items
                    .last()
                    .and_then(|i| i.oid.as_ref())
                    .ok_or_else(|| invalid("missing pinned source OID"))?;
                true
            } else if opts.force_delete {
                validate_branch_name(b)?;
                !occupied && branch_exists(&repo, b)?
            } else if b == plan.default {
                false
            } else {
                validate_branch_name(b)?;
                let proof = check_branch_integration(&repo, b, &plan.default)?;
                if proof.is_integrated() && (proof.source_oid.is_none() || occupied) {
                    let why = if proof.source_oid.is_none() {
                        "no proven source OID"
                    } else {
                        "checked out in another worktree"
                    };
                    return Err(WtError::SafetyGate {
                        gate: "branch-delete".into(),
                        path: repo.git_common_dir.clone(),
                        reason: format!("branch `{b}` retained: {why}"),
                    });
                }
                proof.is_integrated()
            }
        } else {
            false
        };
        let reclaimed_slot =
            SlotAllocator::new(&repo.git_common_dir, &repo.repo_name, cfg.port_stride)
                .list_unlocked()?
                .iter()
                .find(|r| r.path == path)
                .map(|r| r.slot);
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
    format!("refs/vwt-backup/{}", sanitize_branch_name(branch))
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
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct MergeDryRunReport {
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
        let target_branch = match &opts.target {
            Some(b) => {
                validate_branch_name(b)?;
                b.clone()
            }
            None => family::merge_target::omitted_in_doc(&repo, &doc, source, &default, true)?,
        };
        let wts = repo.list_worktrees()?;
        let source_branch = wts
            .iter()
            .find(|w| w.path == source)
            .and_then(|w| w.branch.clone())
            .ok_or_else(|| pre("cannot merge detached HEAD"))?;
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
        let dirty = dirty_files_porcelain_z(&repo, source)?;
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
            && (opts.squash || (source_oid != target_oid && !(opts.rebase && behind)));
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
        let preserved_reason = if family::merge_target::nonleaf(&doc, source)? {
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
        Ok(MergeDryRunReport {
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

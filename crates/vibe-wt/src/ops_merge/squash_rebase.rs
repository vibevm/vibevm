specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
);
use super::*;
use std::ffi::OsStr;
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
    let args = ["diff", "--name-only", "-z", old_oid, new_oid];
    let diff_out = repo.git(&repo.git_common_dir, &args)?;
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
    let spec = format!("{full_ref}^{{commit}}");
    let args = ["rev-parse", "--verify", "--end-of-options", &spec];
    let out = repo.git(&repo.git_common_dir, &args)?;
    Ok(out
        .success
        .then(|| out.stdout_trimmed())
        .filter(|oid| !oid.is_empty()))
}
pub(crate) fn is_ancestor(repo: &RepoContext, ancestor: &str, descendant: &str) -> WtResult<bool> {
    let args = ["merge-base", "--is-ancestor", ancestor, descendant];
    Ok(repo.git(&repo.git_common_dir, &args)?.success)
}
pub(super) fn commit_tree_with_fallback_author(
    repo: &RepoContext,
    path: &Path,
    tree: &str,
    parent: &str,
    msg: &str,
) -> WtResult<String> {
    let args = ["commit-tree", tree, "-p", parent, "-m", msg];
    let out = repo.git(path, &args)?;
    if out.success {
        return Ok(out.stdout_trimmed());
    }
    let out = crate::git::run_git(
        path,
        &args,
        &[
            ("GIT_AUTHOR_NAME", OsStr::new("vwt")),
            ("GIT_AUTHOR_EMAIL", OsStr::new("vwt@localhost")),
            ("GIT_COMMITTER_NAME", OsStr::new("vwt")),
            ("GIT_COMMITTER_EMAIL", OsStr::new("vwt@localhost")),
        ],
        Some(&repo.audit),
    )?;
    if out.success {
        Ok(out.stdout_trimmed())
    } else {
        Err(WtError::Git {
            args: "commit-tree".into(),
            stderr: String::from_utf8_lossy(&out.stderr).trim().into(),
            code: out.status_code,
        })
    }
}
pub(super) fn before_merge(repo: &RepoContext, path: &Path, env: &crate::WtEnv) {
    crate::local_history::hooks::before_worktree_mutation(
        &repo.git_common_dir,
        path,
        env,
        None,
        crate::local_history::HistoryReason::BeforeMerge,
        Some("merge"),
    );
}
pub(super) fn execute_squash_and_rebase(
    repo: &RepoContext,
    path: &Path,
    source: &str,
    target: &str,
    old: &str,
    opts: &MergeOptions,
    env: &crate::WtEnv,
) -> WtResult<()> {
    if source == target {
        return Ok(());
    }
    let capture = || {
        crate::local_history::hooks::before_worktree_mutation(
            &repo.git_common_dir,
            path,
            env,
            None,
            crate::local_history::HistoryReason::BeforeRebase,
            Some("merge rebase"),
        );
    };
    let head = repo.git_checked(path, &["rev-parse", "--verify", "HEAD"])?;
    if opts.squash {
        let parent = if opts.rebase {
            let c = &repo.git_common_dir;
            let out = repo.git(
                c,
                &["--git-dir", &c.to_string_lossy(), "merge-base", old, &head],
            )?;
            if !out.success || out.stdout_trimmed().is_empty() {
                return Err(WtError::MergePrecondition {
                    reason: format!("branches `{source}` and `{target}` share no common ancestor"),
                });
            }
            out.stdout_trimmed()
        } else {
            if !is_ancestor(repo, old, &head)? {
                return Err(WtError::MergePrecondition {
                    reason: format!(
                        "branch `{source}` is not fast-forwardable onto `{target}`; re-run with `--rebase`"
                    ),
                });
            }
            old.to_owned()
        };
        if !dirty_files_porcelain_z(repo, path)?.is_empty() {
            let mut args = vec!["add".to_owned(), "-A".into(), "--".into(), ".".into()];
            args.extend(
                opts.carry_paths
                    .iter()
                    .map(|p| format!(":(exclude,literal){}", p.display())),
            );
            repo.git_checked(path, &args.iter().map(String::as_str).collect::<Vec<_>>())?;
        }
        let tree = repo.git_checked(path, &["write-tree"])?;
        let msg = opts
            .message
            .clone()
            .unwrap_or_else(|| format!("squash: merge {source} into {target}"));
        let oid = commit_tree_with_fallback_author(repo, path, &tree, &parent, &msg)?;
        capture();
        repo.git_checked(path, &["reset", "--hard", &oid])?;
        if parent == old {
            return Ok(());
        }
    }
    if opts.rebase {
        capture();
        repo.git_checked(
            path,
            &["rebase", "--no-update-refs", "--end-of-options", target],
        )?;
    }
    Ok(())
}
pub(crate) fn validate_message(opts: &MergeOptions) -> WtResult<()> {
    if opts.message.is_some() && !opts.squash {
        return Err(WtError::InvalidInput {
            field: "message".into(),
            reason: "`-m`/`--message` requires `--squash`".into(),
        });
    }
    Ok(())
}
pub(crate) fn borrower_reason(
    repo: &RepoContext,
    path: &Path,
    cfg: &ResolvedConfig,
) -> WtResult<Option<String>> {
    let configured = crate::ops_remove::unmerged::collect_configured_hydrate_paths(cfg);
    let hits = crate::borrow_guard::find_incoming_symlink_borrowers(
        repo,
        &[canonicalize_with_parents(path)],
        &configured,
    )?;
    Ok((!hits.is_empty()).then(|| {
        let summary = hits
            .iter()
            .map(|h| {
                h.borrower_branch
                    .clone()
                    .unwrap_or_else(|| h.borrower_worktree.display().to_string())
            })
            .collect::<Vec<_>>()
            .join(", ");
        format!("merged; source worktree retained (borrowed via symlink: {summary})")
    }))
}

pub(super) fn lock_merge(
    repo: &RepoContext,
    env: &crate::WtEnv,
    worktrees: &[WorktreeInfo],
    canon_source: &Path,
    source_branch: &str,
    target_branch: &str,
) -> WtResult<(
    crate::lease::MutationLeaseGuard,
    Option<crate::lease::MutationLeaseGuard>,
    Option<PathBuf>,
)> {
    let tp = target_path(worktrees, canon_source, source_branch, target_branch);
    use crate::lease;
    let common = &repo.git_common_dir;
    let remedy = "wait for the active agent to exit";
    let mut paths = vec![canon_source];
    paths.extend(tp.as_deref());
    paths.sort();
    for path in paths {
        lease::ensure_op_lock_file_for_live(common, path)?;
    }
    lease::ensure_unleased_strict_readonly(common, canon_source, remedy)?;
    if let Some(t) = tp.as_deref() {
        lease::ensure_not_foreign_leased_readonly(common, t, env, remedy)?;
    }
    let source = || lease::acquire_mutation_lease_guard(common, canon_source, remedy);
    let target = |t: &Path| {
        lease::acquire_owner_serialized_lease_guard(common, t, env, lease::OWNER_SYNC_WAIT, remedy)
    };
    let (_source_lease, target_lease) = match tp.as_deref() {
        Some(t) if t < canon_source => {
            let first = target(t)?;
            (source()?, Some(first))
        }
        t => (source()?, t.map(target).transpose()?),
    };
    Ok((_source_lease, target_lease, tp))
}
pub(super) fn revalidate(
    repo: &RepoContext,
    canon_source: &Path,
    source_branch: &str,
    target_branch: &str,
    tp: &Option<PathBuf>,
) -> WtResult<()> {
    let current = repo.list_worktrees()?;
    if !current
        .iter()
        .any(|w| w.path == canon_source && w.branch.as_deref() == Some(source_branch))
        || &target_path(&current, canon_source, source_branch, target_branch) != tp
    {
        return Err(WtError::MergePrecondition {
            reason: "worktree registration or branch changed during merge; retry".into(),
        });
    }
    Ok(())
}
fn target_path(
    wts: &[WorktreeInfo],
    canon_source: &Path,
    source_branch: &str,
    target_branch: &str,
) -> Option<PathBuf> {
    wts.iter()
        .find(|w| {
            source_branch != target_branch
                && w.branch.as_deref() == Some(target_branch)
                && w.path != canon_source
        })
        .map(|w| canonicalize_with_parents(&w.path))
}

//! Resolution of ordinary (non-family) switch destinations.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
use super::*;
pub(super) fn resolve_or_create_target(
    repo: &RepoContext,
    cwd: &Path,
    cfg: &ResolvedConfig,
    worktrees: &[WorktreeInfo],
    default_branch: &str,
    raw_target: &str,
    opts: &SwitchOptions,
) -> WtResult<SwitchResolution> {
    if raw_target == "@" {
        let cur = repo
            .worktree_root
            .clone()
            .ok_or_else(|| WtError::WorktreeNotFound {
                query: "@".to_owned(),
            })?;
        let branch = worktrees
            .iter()
            .find(|w| w.path == cur)
            .and_then(|w| w.branch.clone());
        return Ok(SwitchResolution {
            target_path: cur,
            branch,
            created: false,
            branch_created: false,
            clobbered_backup: None,
        });
    }

    if raw_target == "-" {
        let prev = read_previous_worktree(&repo.git_common_dir, repo.worktree_root.as_deref())?;
        let branch = worktrees
            .iter()
            .find(|w| w.path == prev)
            .and_then(|w| w.branch.clone());
        return Ok(SwitchResolution {
            target_path: prev,
            branch,
            created: false,
            branch_created: false,
            clobbered_backup: None,
        });
    }

    let resolved_name = if raw_target == "^" {
        default_branch.to_owned()
    } else {
        raw_target.to_owned()
    };

    let create = opts.create || opts.require_new_branch;
    if !create {
        if let Some(existing) = worktrees
            .iter()
            .find(|w| w.branch.as_deref() == Some(resolved_name.as_str()))
        {
            return Ok(SwitchResolution {
                target_path: existing.path.clone(),
                branch: existing.branch.clone(),
                created: false,
                branch_created: false,
                clobbered_backup: None,
            });
        }
        let path_candidate = {
            let p = Path::new(&resolved_name);
            if p.is_absolute() {
                canonicalize_with_parents(p)
            } else {
                canonicalize_with_parents(&cwd.join(p))
            }
        };
        if let Some(existing) = worktrees.iter().find(|w| w.path == path_candidate) {
            return Ok(SwitchResolution {
                target_path: existing.path.clone(),
                branch: existing.branch.clone(),
                created: false,
                branch_created: false,
                clobbered_backup: None,
            });
        }
    }

    validate_branch_name(&resolved_name)?;
    let local_branch_exists = branch_exists(repo, &resolved_name)?;
    if opts.require_new_branch && local_branch_exists {
        return Err(WtError::InvalidBranchName {
            name: resolved_name,
            reason: "branch already exists; a fresh branch is required".into(),
        });
    }
    if !create && !local_branch_exists {
        return Err(WtError::WorktreeNotFound {
            query: resolved_name,
        });
    }

    let dest = compute_destination_path(repo, cwd, cfg, &resolved_name, opts)?;
    validate_candidate_worktree_path(repo, worktrees, &dest)?;

    let clobbered_backup = if fs::symlink_metadata(&dest).is_ok() {
        if !opts.clobber {
            return Err(WtError::PathOverlap {
                candidate: dest.clone(),
                existing: dest,
            });
        }
        Some(atomic_clobber_backup(&dest)?)
    } else {
        None
    };

    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|err| WtError::io(parent, err))?;
    }

    let create_flag = create && !local_branch_exists;
    let base_ref = if create_flag {
        opts.base.as_deref()
    } else {
        None
    };
    let add_args = worktree_add_args(&dest, &resolved_name, base_ref, create_flag)?;
    let arg_refs: Vec<&str> = add_args.iter().map(String::as_str).collect();
    let out = repo.git(&repo.git_common_dir, &arg_refs)?;
    if !out.success {
        // Deliberately NO destructive `git branch -D` rollback on failed worktree add.
        return Err(WtError::Git {
            args: add_args.join(" "),
            stderr: String::from_utf8_lossy(&out.stderr).trim().to_owned(),
            code: out.status_code,
        });
    }

    Ok(SwitchResolution {
        target_path: canonicalize_with_parents(&dest),
        branch: Some(resolved_name),
        created: true,
        branch_created: create_flag,
        clobbered_backup,
    })
}

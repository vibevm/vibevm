//! Unconditional removal safety gates, dirty-tree inspection, and `refs/vwt/backup`
//! temporary-index commit helpers shared by `ops_remove` and `ops_merge`.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs;
use std::ops::Bound;
use std::path::{Component, Path, PathBuf};

use crate::error::{WtError, WtResult};
use crate::git::{RepoContext, WorktreeInfo, canonicalize_with_parents, run_git};

/// Verified linked-worktree admin directory (`<git-common-dir>/worktrees/<reg_id>`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct VerifiedWorktreeAdmin {
    pub wt_admin_dir: PathBuf,
    pub reg_id: String,
}

/// Gate 1: Verify bidirectional ownership backlink `<wt>/.git` <-> `<common>/worktrees/<id>/gitdir`.
///
/// `--force` NEVER skips this gate.
pub(crate) fn verify_ownership_backlink(
    repo: &RepoContext,
    wt_path: &Path,
) -> WtResult<VerifiedWorktreeAdmin> {
    let canon_wt = canonicalize_with_parents(wt_path);
    let dot_git = canon_wt.join(".git");
    let meta = fs::symlink_metadata(&dot_git).map_err(|_| WtError::SafetyGate {
        gate: "ownership-backlink".to_owned(),
        path: canon_wt.clone(),
        reason: "missing `.git` file inside linked worktree".to_owned(),
    })?;
    if !meta.file_type().is_file() {
        return Err(WtError::SafetyGate {
            gate: "ownership-backlink".to_owned(),
            path: canon_wt,
            reason: "`.git` is not a regular linked-worktree gitfile".to_owned(),
        });
    }

    let raw_gitfile = fs::read_to_string(&dot_git).map_err(|err| WtError::io(&dot_git, err))?;
    let gitdir_spec = raw_gitfile
        .lines()
        .next()
        .and_then(|line| line.strip_prefix("gitdir:"))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| WtError::SafetyGate {
            gate: "ownership-backlink".to_owned(),
            path: canon_wt.clone(),
            reason: "`.git` file does not contain a valid `gitdir:` pointer".to_owned(),
        })?;

    let raw_admin = PathBuf::from(gitdir_spec);
    let joined_admin = if raw_admin.is_absolute() {
        raw_admin
    } else {
        canon_wt.join(raw_admin)
    };
    let wt_admin_dir = canonicalize_with_parents(&joined_admin);
    let expected_worktrees_dir = canonicalize_with_parents(&repo.git_common_dir.join("worktrees"));
    let rel_under_worktrees = wt_admin_dir
        .strip_prefix(&expected_worktrees_dir)
        .map_err(|_| WtError::SafetyGate {
            gate: "ownership-backlink".to_owned(),
            path: canon_wt.clone(),
            reason: format!(
                "gitdir `{}` does not reside under `{}`",
                wt_admin_dir.display(),
                expected_worktrees_dir.display()
            ),
        })?;

    let mut comps = rel_under_worktrees.components();
    let reg_id = match (comps.next(), comps.next()) {
        (Some(Component::Normal(id)), None) => id.to_string_lossy().into_owned(),
        _ => {
            return Err(WtError::SafetyGate {
                gate: "ownership-backlink".to_owned(),
                path: canon_wt,
                reason: "gitdir does not point to a direct `<common>/worktrees/<id>` entry"
                    .to_owned(),
            });
        }
    };

    let backlink_file = wt_admin_dir.join("gitdir");
    let raw_backlink = fs::read_to_string(&backlink_file).map_err(|_| WtError::SafetyGate {
        gate: "ownership-backlink".to_owned(),
        path: canon_wt.clone(),
        reason: format!("missing backlink file `{}`", backlink_file.display()),
    })?;
    let backlink_trimmed = raw_backlink.trim();
    let backlink_path = PathBuf::from(backlink_trimmed);
    let resolved_backlink = if backlink_path.is_absolute() {
        canonicalize_with_parents(&backlink_path)
    } else {
        canonicalize_with_parents(&wt_admin_dir.join(backlink_path))
    };
    let expected_dot_git = canonicalize_with_parents(&dot_git);
    if resolved_backlink != expected_dot_git {
        return Err(WtError::SafetyGate {
            gate: "ownership-backlink".to_owned(),
            path: canon_wt,
            reason: format!(
                "admin backlink `{}` does not point back to `{}`",
                resolved_backlink.display(),
                expected_dot_git.display()
            ),
        });
    }

    Ok(VerifiedWorktreeAdmin {
        wt_admin_dir,
        reg_id,
    })
}

/// Gate 2: Check `<wt_admin_dir>/locked` directly on disk (`--force` NEVER overrides).
pub(crate) fn is_locked_on_disk(wt_admin_dir: &Path) -> bool {
    fs::symlink_metadata(wt_admin_dir.join("locked")).is_ok()
}

/// Gate 3: Return `true` when `wt_path` is the repository's primary/main worktree.
pub(crate) fn is_main_worktree(repo: &RepoContext, wt_path: &Path) -> bool {
    let canon_wt = canonicalize_with_parents(wt_path);
    if !repo.is_bare && canon_wt == repo.repo_root {
        return true;
    }
    fs::symlink_metadata(canon_wt.join(".git")).is_ok_and(|m| m.is_dir())
}

/// Gate 4: `BTreeSet` canonical path range check for nested worktrees inside `target_wt`.
///
/// Rust's `PathBuf::Ord` compares path components, so every strict descendant of
/// `canon_target` sorts immediately after `canon_target`.
pub(crate) fn find_nested_worktree(
    target_wt: &Path,
    all_worktrees: &[WorktreeInfo],
) -> Option<PathBuf> {
    let canon_target = canonicalize_with_parents(target_wt);
    let set: BTreeSet<PathBuf> = all_worktrees
        .iter()
        .map(|wt| canonicalize_with_parents(&wt.path))
        .collect();
    if let Some(candidate) = set
        .range((Bound::Excluded(canon_target.clone()), Bound::Unbounded))
        .next()
        && candidate.starts_with(&canon_target)
    {
        return Some(candidate.clone());
    }
    None
}

/// Collect dirty / untracked file paths in `wt_path` via `git status --porcelain -z -uall`.
pub(crate) fn dirty_files_porcelain_z(repo: &RepoContext, wt_path: &Path) -> WtResult<Vec<String>> {
    let out = repo.git(wt_path, &["status", "--porcelain", "-z", "-uall"])?;
    if !out.success {
        return Err(WtError::Git {
            args: "status --porcelain -z -uall".to_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).trim().to_owned(),
            code: out.status_code,
        });
    }
    Ok(parse_porcelain_z_paths(&out.stdout))
}

fn parse_porcelain_z_paths(raw: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    let mut iter = raw.split(|&b| b == 0).filter(|s| !s.is_empty());
    while let Some(entry) = iter.next() {
        if entry.len() < 4 {
            continue;
        }
        let x = entry[0];
        let y = entry[1];
        let path = String::from_utf8_lossy(&entry[3..]).into_owned();
        if !path.is_empty() {
            out.push(path);
        }
        if (matches!(x, b'R' | b'C') || matches!(y, b'R' | b'C'))
            && let Some(orig) = iter.next()
        {
            let orig_path = String::from_utf8_lossy(orig).into_owned();
            if !orig_path.is_empty() {
                out.push(orig_path);
            }
        }
    }
    out
}

/// Snapshot the entire working tree (staged + unstaged + untracked) using an
/// isolated temporary `GIT_INDEX_FILE` and record the resulting commit at
/// `refs/vwt/backup/<sanitized_branch>`.
pub(crate) fn create_backup_commit(
    repo: &RepoContext,
    wt_path: &Path,
    branch_label: &str,
    message: &str,
) -> WtResult<String> {
    let tmp_dir = tempfile::tempdir().map_err(|err| WtError::io(wt_path, err))?;
    let tmp_index = tmp_dir.path().join("index");
    let extra_env: [(&str, &OsStr); 1] = [("GIT_INDEX_FILE", tmp_index.as_os_str())];

    let head_out = repo.git(wt_path, &["rev-parse", "--verify", "HEAD"])?;
    let head_oid = if head_out.success {
        let oid = head_out.stdout_trimmed();
        if oid.is_empty() { None } else { Some(oid) }
    } else {
        None
    };

    if let Some(oid) = &head_oid {
        let rt = run_git(wt_path, &["read-tree", oid], &extra_env, Some(&repo.audit))?;
        if !rt.success {
            return Err(WtError::Git {
                args: format!("read-tree {oid}"),
                stderr: String::from_utf8_lossy(&rt.stderr).trim().to_owned(),
                code: rt.status_code,
            });
        }
    }

    let add_out = run_git(wt_path, &["add", "-A"], &extra_env, Some(&repo.audit))?;
    if !add_out.success {
        return Err(WtError::Git {
            args: "add -A".to_owned(),
            stderr: String::from_utf8_lossy(&add_out.stderr).trim().to_owned(),
            code: add_out.status_code,
        });
    }

    let tree_out = run_git(wt_path, &["write-tree"], &extra_env, Some(&repo.audit))?;
    if !tree_out.success {
        return Err(WtError::Git {
            args: "write-tree".to_owned(),
            stderr: String::from_utf8_lossy(&tree_out.stderr).trim().to_owned(),
            code: tree_out.status_code,
        });
    }
    let tree_oid = tree_out.stdout_trimmed();

    let mut commit_args: Vec<&str> = vec!["commit-tree", &tree_oid];
    if let Some(oid) = &head_oid {
        commit_args.push("-p");
        commit_args.push(oid);
    }
    commit_args.push("-m");
    commit_args.push(message);

    // Supply fallback author/committer identity if repo/global git config omits it.
    let commit_env: [(&str, &OsStr); 4] = [
        ("GIT_AUTHOR_NAME", OsStr::new("vwt-backup")),
        ("GIT_AUTHOR_EMAIL", OsStr::new("vwt-backup@localhost")),
        ("GIT_COMMITTER_NAME", OsStr::new("vwt-backup")),
        ("GIT_COMMITTER_EMAIL", OsStr::new("vwt-backup@localhost")),
    ];
    let commit_out = run_git(wt_path, &commit_args, &commit_env, Some(&repo.audit))?;
    if !commit_out.success {
        return Err(WtError::Git {
            args: commit_args.join(" "),
            stderr: String::from_utf8_lossy(&commit_out.stderr)
                .trim()
                .to_owned(),
            code: commit_out.status_code,
        });
    }
    let commit_oid = commit_out.stdout_trimmed();

    let backup_ref = super::unmerged::format_unified_backup_ref(branch_label);
    let common = repo.git_common_dir.to_string_lossy().into_owned();
    let update = repo.git(
        &repo.git_common_dir,
        &[
            "--git-dir",
            &common,
            "update-ref",
            "--no-deref",
            &backup_ref,
            &commit_oid,
            "",
        ],
    )?;
    if !update.success {
        return Err(WtError::Git {
            args: format!("update-ref {backup_ref} {commit_oid}"),
            stderr: String::from_utf8_lossy(&update.stderr).trim().to_owned(),
            code: update.status_code,
        });
    }
    Ok(backup_ref)
}

/// Detect whether any git state-machine operation (merge, rebase, cherry-pick,
/// revert, bisect) is currently in progress in `wt_git_dir`.
pub(crate) fn git_operation_in_progress(wt_git_dir: &Path) -> Option<&'static str> {
    const MARKERS: [(&str, &str); 7] = [
        ("MERGE_HEAD", "merge"),
        ("REBASE_HEAD", "rebase"),
        ("rebase-merge", "rebase"),
        ("rebase-apply", "rebase"),
        ("CHERRY_PICK_HEAD", "cherry-pick"),
        ("REVERT_HEAD", "revert"),
        ("BISECT_LOG", "bisect"),
    ];
    for (marker, label) in MARKERS {
        if wt_git_dir.join(marker).exists() {
            return Some(label);
        }
    }
    None
}

/// Resolve the canonical per-worktree `git-dir` for `wt_path`.
pub(crate) fn resolve_worktree_git_dir(repo: &RepoContext, wt_path: &Path) -> WtResult<PathBuf> {
    let raw = repo.git_checked(wt_path, &["rev-parse", "--git-dir"])?;
    let p = PathBuf::from(raw);
    let joined = if p.is_absolute() { p } else { wt_path.join(p) };
    Ok(canonicalize_with_parents(&joined))
}

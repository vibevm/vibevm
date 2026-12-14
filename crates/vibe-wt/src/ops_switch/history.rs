//! Switch history (`<common>/vwt/switch-history.json`), candidate path safety,
//! non-destructive `--clobber`, and direct TTY `-x` execution helpers.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::config::{ResolvedConfig, TemplateVars, expand_worktree_path};
use crate::env::WtEnv;
use crate::error::{WtError, WtResult};
use crate::git::{INHERITED_GIT_PATH_VARS, RepoContext, WorktreeInfo, canonicalize_with_parents};
use crate::ops_switch::SwitchOptions;
use crate::ops_switch::init::preview_slot;
use crate::shell::{SymlinkMapping, preserve_subdir};
use crate::slots::SlotAllocator;

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct SwitchHistory {
    current: Option<PathBuf>,
    previous: Option<PathBuf>,
}

pub(crate) fn compute_destination_path(
    repo: &RepoContext,
    cwd: &Path,
    cfg: &ResolvedConfig,
    branch: &str,
    opts: &SwitchOptions,
) -> WtResult<PathBuf> {
    if let Some(explicit) = &opts.path {
        let resolved = if explicit.is_absolute() {
            explicit.clone()
        } else {
            cwd.join(explicit)
        };
        return Ok(canonicalize_with_parents(&resolved));
    }

    let allocator = SlotAllocator::new(&repo.git_common_dir, &repo.repo_name, cfg.port_stride);
    let live_paths = repo
        .list_worktrees()
        .map(|wts| wts.into_iter().map(|w| w.path).collect::<Vec<_>>())
        .unwrap_or_default();
    let next_slot = preview_slot(&allocator, Path::new(""), false, &live_paths).ok();
    let repo_path_str = repo.repo_root.to_string_lossy().into_owned();
    let vars = TemplateVars {
        repo: &repo.repo_name,
        repo_path: &repo_path_str,
        branch,
        slot: next_slot,
    };
    let expanded = if crate::template::is_jinja(&cfg.worktree_path_template) {
        let args = crate::cli::EvalArgs {
            template: cfg.worktree_path_template.clone(),
            branch: Some(branch.into()),
            slot: next_slot,
            context: crate::cli::EvalContext::Path,
        };
        crate::template::eval_repository_template(&args, repo, cwd, cfg, &serde_json::Value::Null)?
    } else {
        expand_worktree_path(&cfg.worktree_path_template, &vars)
    };
    let expanded_path = PathBuf::from(expanded);
    let base_dir = if repo.is_hidden_bare {
        &repo.git_common_dir
    } else {
        &repo.repo_root
    };
    let candidate = if expanded_path.is_absolute() {
        expanded_path
    } else {
        base_dir.join(expanded_path)
    };
    Ok(canonicalize_with_parents(&candidate))
}

pub(crate) fn validate_candidate_worktree_path(
    repo: &RepoContext,
    worktrees: &[WorktreeInfo],
    candidate: &Path,
) -> WtResult<()> {
    validate_candidate_worktree_path_for_branch(repo, worktrees, candidate, None)
}
pub(crate) fn validate_candidate_worktree_path_for_branch(
    repo: &RepoContext,
    worktrees: &[WorktreeInfo],
    candidate: &Path,
    requested_branch: Option<&str>,
) -> WtResult<()> {
    let canon = canonicalize_with_parents(candidate);
    if paths_overlap(&canon, &repo.git_common_dir) {
        return Err(WtError::PathOverlap {
            candidate: canon,
            existing: repo.git_common_dir.clone(),
        });
    }
    for wt in worktrees {
        let existing = canonicalize_with_parents(&wt.path);
        if canon == existing
            && let Some(branch) = requested_branch
        {
            return Err(WtError::WorktreePathOccupied {
                requested_branch: branch.into(),
                path: canon,
                occupant_branch: wt.branch.clone(),
            });
        }
        if paths_overlap(&canon, &existing) {
            return Err(WtError::PathOverlap {
                candidate: canon,
                existing,
            });
        }
    }
    Ok(())
}

fn paths_overlap(a: &Path, b: &Path) -> bool {
    a == b || a.starts_with(b) || b.starts_with(a)
}

pub(crate) fn atomic_clobber_backup(blocking: &Path) -> WtResult<PathBuf> {
    let epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let base_name = blocking
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "worktree".to_owned());
    let parent = blocking.parent().unwrap_or_else(|| Path::new("."));
    for seq in 0u32..1_000 {
        let name = if seq == 0 {
            format!("{base_name}.bak.{epoch}")
        } else {
            format!("{base_name}.bak.{epoch}.{seq}")
        };
        let backup = parent.join(name);
        if fs::symlink_metadata(&backup).is_err() {
            fs::rename(blocking, &backup).map_err(|err| WtError::io(blocking, err))?;
            return Ok(backup);
        }
    }
    Err(WtError::PathOverlap {
        candidate: blocking.to_path_buf(),
        existing: blocking.to_path_buf(),
    })
}

pub(crate) fn compute_cd_path(
    env: &WtEnv,
    cwd: &Path,
    source_wt: Option<&Path>,
    target_wt: &Path,
    no_cd: bool,
) -> Option<PathBuf> {
    if no_cd {
        return None;
    }
    let with_subdir = match (env.shell_cwd.as_deref(), source_wt) {
        (Some(shell_cwd), Some(src)) => preserve_subdir(shell_cwd, src, target_wt),
        _ => target_wt.to_path_buf(),
    };
    let mapped = SymlinkMapping::from_env(env, cwd)
        .map(|m| m.to_logical(&with_subdir))
        .unwrap_or(with_subdir);
    Some(mapped)
}

pub(crate) fn spawn_execute_command(
    argv: &[String],
    target_dir: &Path,
    slot: Option<u32>,
    port_offset: Option<u32>,
) -> WtResult<i32> {
    let Some((prog, rest)) = argv.split_first() else {
        return Ok(0);
    };
    let mut cmd = Command::new(prog);
    cmd.args(rest).current_dir(target_dir);
    for var in INHERITED_GIT_PATH_VARS {
        cmd.env_remove(var);
    }
    cmd.env("VWT_WORKTREE", target_dir);
    if let Some(s) = slot {
        cmd.env("VWT_SLOT", s.to_string());
    }
    if let Some(p) = port_offset {
        cmd.env("VWT_PORT_OFFSET", p.to_string());
    }
    let status = cmd.status().map_err(|err| WtError::io(target_dir, err))?;
    Ok(status.code().unwrap_or(1))
}

fn switch_history_path(git_common_dir: &Path) -> PathBuf {
    git_common_dir.join("vwt").join("switch-history.json")
}

pub(crate) fn record_switch_history(git_common_dir: &Path, from: &Path, to: &Path) -> WtResult<()> {
    let canon_from = canonicalize_with_parents(from);
    let canon_to = canonicalize_with_parents(to);
    if canon_from == canon_to {
        return Ok(());
    }
    let path = switch_history_path(git_common_dir);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| WtError::io(parent, err))?;
    }
    let hist = SwitchHistory {
        current: Some(canon_to),
        previous: Some(canon_from),
    };
    let encoded = serde_json::to_string_pretty(&hist).map_err(|err| WtError::ConfigSerialize {
        path: path.clone(),
        message: err.to_string(),
    })?;
    fs::write(&path, encoded).map_err(|err| WtError::io(&path, err))
}

pub(crate) fn read_previous_worktree(
    git_common_dir: &Path,
    current_wt: Option<&Path>,
) -> WtResult<PathBuf> {
    let path = switch_history_path(git_common_dir);
    let raw = match fs::read_to_string(&path) {
        Ok(s) => s,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Err(WtError::NoSwitchHistory);
        }
        Err(err) => return Err(WtError::io(&path, err)),
    };
    let hist: SwitchHistory = serde_json::from_str(&raw).map_err(|err| WtError::ConfigParse {
        path,
        message: err.to_string(),
    })?;
    let canon_cur = current_wt.map(canonicalize_with_parents);
    let candidate = match (hist.previous, hist.current) {
        (Some(prev), _) if canon_cur.as_ref() != Some(&prev) && prev.exists() => Some(prev),
        (_, Some(cur)) if canon_cur.as_ref() != Some(&cur) && cur.exists() => Some(cur),
        (Some(prev), _) if prev.exists() => Some(prev),
        _ => None,
    };
    candidate.ok_or(WtError::NoSwitchHistory)
}

pub(crate) fn branch_exists(repo: &RepoContext, branch: &str) -> WtResult<bool> {
    let common = repo.git_common_dir.to_string_lossy().into_owned();
    let full_ref = format!("refs/heads/{branch}");
    let out = repo.git(
        &repo.git_common_dir,
        &[
            "--git-dir",
            &common,
            "show-ref",
            "--verify",
            "--quiet",
            &full_ref,
        ],
    )?;
    match out.status_code {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        code => Err(WtError::Git {
            args: format!("show-ref --verify --quiet {full_ref}"),
            stderr: String::from_utf8_lossy(&out.stderr).trim().to_owned(),
            code,
        }),
    }
}

pub(crate) fn strip_trailing_slash(raw: &str) -> String {
    if raw.len() > 1 {
        raw.trim_end_matches(['/', '\\']).to_owned()
    } else {
        raw.to_owned()
    }
}

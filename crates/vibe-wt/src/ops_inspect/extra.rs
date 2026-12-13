//! Disk usage and cross-worktree execution.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};

use crate::config::{CliConfigOverrides, ResolvedConfig};
use crate::env::WtEnv;
use crate::error::{WtError, WtResult};
use crate::git::{INHERITED_GIT_PATH_VARS, RepoContext};
use crate::ops_inspect::resolve_target_repos;
use crate::ops_remove::gates::is_main_worktree;
use crate::slots::SlotAllocator;

/// Per-worktree disk usage row emitted by `vwt df`.
///
/// ```
/// use std::path::PathBuf;
/// use vibe_wt::ops_inspect::DfEntry;
///
/// let entry = DfEntry {
///     repo_name: "demo".into(),
///     worktree_path: PathBuf::from("/ws/demo"),
///     branch: Some("main".into()),
///     files: 10,
///     apparent_bytes: 4096,
///     physical_bytes: 4096,
///     cow_saved_bytes: 0,
/// };
/// assert_eq!(entry.cow_saved_bytes, 0);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct DfEntry {
    /// Repository short name.
    pub repo_name: String,
    /// Worktree directory path.
    pub worktree_path: PathBuf,
    /// Checked-out branch name, if attached.
    pub branch: Option<String>,
    /// Number of regular files scanned.
    pub files: u64,
    /// Sum of logical file sizes (`meta.len()`).
    pub apparent_bytes: u64,
    /// Allocated physical bytes (`blocks * 512` on Unix, deduplicated by `(dev, ino)`).
    pub physical_bytes: u64,
    /// Estimated CoW / hardlink / sparse savings (`apparent.saturating_sub(physical)`).
    pub cow_saved_bytes: u64,
}

/// Aggregated disk usage summary returned by [`run_df`].
///
/// ```
/// use vibe_wt::ops_inspect::DfReport;
///
/// let report = DfReport::default();
/// assert_eq!(report.total_apparent_bytes, 0);
/// ```
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct DfReport {
    /// Whether `--all` multi-repo aggregation was requested.
    pub all_repos: bool,
    /// Per-worktree disk usage entries.
    pub entries: Vec<DfEntry>,
    /// Sum of apparent bytes across all scanned worktrees.
    pub total_apparent_bytes: u64,
    /// Sum of physical bytes across all scanned worktrees.
    pub total_physical_bytes: u64,
    /// Total estimated CoW / hardlink savings across all scanned worktrees.
    pub total_cow_saved_bytes: u64,
}

/// Per-worktree execution receipt returned by [`run_for_each`].
///
/// ```
/// use std::path::PathBuf;
/// use vibe_wt::ops_inspect::ForEachEntryResult;
///
/// let res = ForEachEntryResult {
///     worktree_path: PathBuf::from("/ws/demo"),
///     branch: Some("main".into()),
///     exit_code: Some(0),
///     success: true,
///     stdout: None, stderr: None, stdout_truncated: false, stderr_truncated: false,
/// };
/// assert!(res.success);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct ForEachEntryResult {
    /// Worktree directory where the command ran.
    pub worktree_path: PathBuf,
    /// Checked-out branch name, if attached.
    pub branch: Option<String>,
    /// Child process exit status code.
    pub exit_code: Option<i32>,
    /// True if child exited with status 0.
    pub success: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stdout: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stderr: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stdout_truncated: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stderr_truncated: bool,
}

/// Summary returned by [`run_for_each`].
///
/// ```
/// use vibe_wt::ops_inspect::ForEachReport;
///
/// let rep = ForEachReport::default();
/// assert!(rep.results.is_empty());
/// ```
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct ForEachReport {
    /// Direct argv invoked in each worktree.
    pub argv: Vec<String>,
    /// Per-worktree execution results.
    pub results: Vec<ForEachEntryResult>,
}

/// Report apparent vs physical CoW disk usage for worktrees in the current
/// repository (or all registered repositories when `all = true`).
///
/// ```
/// use std::process::Command;
/// use vibe_wt::env::WtEnv;
/// use vibe_wt::ops_inspect::run_df;
///
/// let dir = tempfile::tempdir().unwrap();
/// assert!(Command::new("git").args(["init", "-q", "-b", "main"]).current_dir(dir.path()).status().unwrap().success());
/// std::fs::write(dir.path().join("hello.txt"), "hello world").unwrap();
/// let report = run_df(dir.path(), &WtEnv::empty(), false).unwrap();
/// assert_eq!(report.entries.len(), 1);
/// assert!(report.total_apparent_bytes >= 11);
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn run_df(cwd: &Path, env: &WtEnv, all: bool) -> WtResult<DfReport> {
    let repos = resolve_target_repos(cwd, env, all)?;
    let mut entries = Vec::new();
    let mut total_apparent = 0u64;
    let mut total_physical = 0u64;

    let mut ordered = Vec::new();
    let mut usage = super::df::Usage::default();
    for repo in repos {
        for wt in repo.list_worktrees()? {
            ordered.push((
                !is_main_worktree(&repo, &wt.path),
                repo.repo_name.clone(),
                wt,
            ));
        }
    }
    ordered.sort_by(|a, b| (a.0, &a.2.path).cmp(&(b.0, &b.2.path)));
    for (_, repo_name, wt) in ordered {
        let (files, apparent, physical) = usage.measure(&wt.path);
        let saved = apparent.saturating_sub(physical);
        total_apparent = total_apparent.saturating_add(apparent);
        total_physical = total_physical.saturating_add(physical);
        entries.push(DfEntry {
            repo_name,
            worktree_path: wt.path,
            branch: wt.branch,
            files,
            apparent_bytes: apparent,
            physical_bytes: physical,
            cow_saved_bytes: saved,
        });
    }

    Ok(DfReport {
        all_repos: all,
        entries,
        total_apparent_bytes: total_apparent,
        total_physical_bytes: total_physical,
        total_cow_saved_bytes: total_apparent.saturating_sub(total_physical),
    })
}

/// Execute direct `argv` across every live worktree in the current repository,
/// scrubbing [`INHERITED_GIT_PATH_VARS`] and passing JSON context on stdin.
///
/// ```
/// use std::process::Command;
/// use vibe_wt::env::WtEnv;
/// use vibe_wt::ops_inspect::run_for_each;
///
/// let dir = tempfile::tempdir().unwrap();
/// assert!(Command::new("git").args(["init", "-q", "-b", "main"]).current_dir(dir.path()).status().unwrap().success());
/// let report = run_for_each(
///     dir.path(),
///     &WtEnv::empty(),
///     &["git".to_owned(), "--version".to_owned()],
/// )
/// .unwrap();
/// assert_eq!(report.results.len(), 1);
/// assert!(report.results[0].success);
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn run_for_each(cwd: &Path, env: &WtEnv, argv: &[String]) -> WtResult<ForEachReport> {
    run_for_each_with_output(cwd, env, argv, false)
}

/// Execute in each worktree, optionally reserving stdout for the caller's JSON.
///
/// ```
/// use vibe_wt::{env::WtEnv, ops_inspect::run_for_each_with_output};
/// let dir = tempfile::tempdir().unwrap();
/// assert!(run_for_each_with_output(dir.path(), &WtEnv::empty(), &[], true).is_err());
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn run_for_each_with_output(
    cwd: &Path,
    env: &WtEnv,
    argv: &[String],
    redirect_stdout_to_stderr: bool,
) -> WtResult<ForEachReport> {
    run_for_each_with_capture(cwd, env, argv, redirect_stdout_to_stderr, false)
}
/// Optionally capture bounded stdout and stderr separately for every command.
/// ```
/// use vibe_wt::run_for_each_with_capture;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn run_for_each_with_capture(
    cwd: &Path,
    env: &WtEnv,
    argv: &[String],
    redirect_stdout_to_stderr: bool,
    capture_output: bool,
) -> WtResult<ForEachReport> {
    let Some((prog, rest)) = argv.split_first() else {
        return Err(WtError::InvalidInput {
            field: "argv".to_owned(),
            reason: "`vwt for-each -- <argv...>` requires at least one command token".to_owned(),
        });
    };
    let repo = RepoContext::discover(cwd)?;
    let cfg = ResolvedConfig::load(
        &repo,
        repo.worktree_root.as_deref(),
        env,
        &CliConfigOverrides::default(),
    )?;
    let allocator = SlotAllocator::new(&repo.git_common_dir, &repo.repo_name, cfg.port_stride);
    let slot_map: BTreeMap<PathBuf, u32> = allocator
        .list()
        .unwrap_or_default()
        .into_iter()
        .map(|r| (r.path, r.slot))
        .collect();

    let mut results = Vec::new();
    for wt in repo.list_worktrees()? {
        let is_primary = is_main_worktree(&repo, &wt.path);
        let slot = crate::resolve_effective_port_slot(&repo, &slot_map, &wt.path);
        let payload = serde_json::json!({
            "repo": repo.repo_name,
            "repo_root": repo.repo_root,
            "worktree_path": wt.path,
            "branch": wt.branch,
            "head": wt.head,
            "slot": slot,
            "is_primary": is_primary,
        });
        let encoded = serde_json::to_vec(&payload).map_err(|err| WtError::ConfigSerialize {
            path: wt.path.clone(),
            message: err.to_string(),
        })?;

        let mut cmd = Command::new(prog);
        cmd.args(rest).current_dir(&wt.path).stdin(Stdio::piped());
        for var in INHERITED_GIT_PATH_VARS {
            cmd.env_remove(var);
        }
        for var in [
            "VWT_HOOK_PHASE",
            "VWT_REPO",
            "VWT_REPO_ROOT",
            "VWT_WORKTREE",
            "VWT_BRANCH",
            "VWT_TARGET_BRANCH",
            "VWT_SLOT",
            "VWT_PORT_OFFSET",
        ] {
            cmd.env_remove(var);
        }
        if !capture_output && redirect_stdout_to_stderr {
            cmd.stdout(Stdio::from(std::io::stderr()));
        }
        cmd.env("VWT_REPO", &repo.repo_name)
            .env("VWT_WORKTREE", &wt.path);
        if let Some(br) = &wt.branch {
            cmd.env("VWT_BRANCH", br);
        }
        if let Some(s) = slot {
            cmd.env("VWT_SLOT", s.to_string());
            cmd.env(
                "VWT_PORT_OFFSET",
                s.saturating_mul(u32::from(cfg.port_stride)).to_string(),
            );
        }

        results.push(super::for_each_io::execute(
            cmd,
            wt,
            &encoded,
            capture_output,
        )?);
    }

    Ok(ForEachReport {
        argv: argv.to_vec(),
        results,
    })
}

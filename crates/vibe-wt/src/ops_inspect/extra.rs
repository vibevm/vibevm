//! Disk usage and cross-worktree execution.

specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
);

use crate::git::canonicalize_with_parents as canon;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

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
///     files: 10,unique_bytes:4096,sleep_reclaimable_bytes:0,sleeping:false,build_owner:"none".into(),rustc_drift:None,
///     apparent_bytes: 4096,
///     physical_bytes: 4096,
///     cow_saved_bytes: 0,
/// };
/// assert_eq!(entry.cow_saved_bytes, 0);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct DfEntry {
    #[serde(default)]
    pub unique_bytes: u64,
    #[serde(default)]
    pub sleep_reclaimable_bytes: u64,
    #[serde(default)]
    pub sleeping: bool,
    #[serde(default)]
    pub build_owner: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rustc_drift: Option<String>,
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
    /// Estimated CoW / hardlink shared block savings (or `apparent - physical` fallback on non-Unix).
    pub cow_saved_bytes: u64,
}

/// External storage, not charged to worktree totals.
/// ```
/// let _:Option<vibe_wt::ops_inspect::DfExternalTarget>=None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct DfExternalTarget {
    pub target_path: PathBuf,
    pub owner_kind: String,
    pub referencing_worktrees: Vec<PathBuf>,
    pub shared_by_multiple: bool,
    pub apparent_bytes: u64,
    pub physical_bytes: u64,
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
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct DfReport {
    #[serde(default)]
    pub external_targets: Vec<DfExternalTarget>,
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
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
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
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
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
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn run_df(cwd: &Path, env: &WtEnv, all: bool) -> WtResult<DfReport> {
    crate::git::audit::without_preview_writes(|| {
        #[derive(Deserialize)]
        struct Sleeping {
            worktree_path: PathBuf,
        }
        let mut ordered = Vec::new();
        let mut external = BTreeMap::new();
        for repo in resolve_target_repos(cwd, env, all)? {
            let repo = Arc::new(repo);
            let asleep = Arc::new(
                super::leaks::ledger::<Sleeping>(repo.git_common_dir.join("vwt/sleep.json"))?
                    .into_iter()
                    .map(|r| canon(&r.worktree_path))
                    .collect::<BTreeSet<_>>(),
            );
            for wt in repo.list_worktrees()? {
                ordered.push((
                    !is_main_worktree(&repo, &wt.path),
                    repo.clone(),
                    asleep.clone(),
                    wt,
                ));
            }
        }
        ordered.sort_by(|a, b| (a.0, &a.3.path).cmp(&(b.0, &b.3.path)));
        let paths: Vec<_> = ordered.iter().map(|x| x.3.path.clone()).collect();
        let mut entries = Vec::new();
        let mut usage = super::df::Usage::default();
        let mut total_apparent = 0u64;
        let mut total_physical = 0u64;
        let mut total_cow_saved = 0u64;
        for ((_, repo, asleep, wt), unique_bytes) in ordered
            .into_iter()
            .zip(super::df::measure_unique_across(&paths))
        {
            let root = canon(&wt.path);
            let cfg =
                ResolvedConfig::load(&repo, Some(&root), env, &CliConfigOverrides::default())?;
            let sleeping = asleep.contains(&root);
            let sleep_reclaimable_bytes =
                if sleeping || crate::git::worktree_has_active_clean_filter(&root)? {
                    0
                } else {
                    cache_bytes(&repo, &root, &cfg)?
                };
            let owner = super::detect_build_owner_readonly(&root, env);
            let rustc_drift = owner
                .target_path
                .as_ref()
                .and_then(|p| super::detect_rustc_drift_readonly(&root, p, env));
            if owner.is_external
                && let Some(path) = owner.target_path
            {
                let (kind, refs) = external
                    .entry(path)
                    .or_insert((owner.kind, BTreeSet::new()));
                if owner.kind.rank() > kind.rank() {
                    *kind = owner.kind;
                }
                refs.insert(root);
            }
            let (files, apparent, physical) = usage.measure(&wt.path);
            let cow_saved = usage.last_shared_bytes;
            total_cow_saved = total_cow_saved.saturating_add(cow_saved);
            total_apparent = total_apparent.saturating_add(apparent);
            total_physical = total_physical.saturating_add(physical);
            entries.push(DfEntry {
                repo_name: repo.repo_name.clone(),
                worktree_path: wt.path,
                branch: wt.branch,
                files,
                apparent_bytes: apparent,
                physical_bytes: physical,
                cow_saved_bytes: cow_saved,
                unique_bytes,
                sleeping,
                sleep_reclaimable_bytes,
                build_owner: owner.label,
                rustc_drift,
            });
        }
        let external_targets = external
            .into_iter()
            .map(|(target_path, (kind, refs))| {
                let (apparent_bytes, physical_bytes) =
                    super::df::measure_standalone_dir(&target_path);
                DfExternalTarget {
                    target_path,
                    owner_kind: kind.as_str().into(),
                    shared_by_multiple: refs.len() > 1,
                    referencing_worktrees: refs.into_iter().collect(),
                    apparent_bytes,
                    physical_bytes,
                }
            })
            .collect();
        Ok(DfReport {
            external_targets,
            all_repos: all,
            entries,
            total_apparent_bytes: total_apparent,
            total_physical_bytes: total_physical,
            total_cow_saved_bytes: total_cow_saved,
        })
    })
}
fn cache_bytes(repo: &RepoContext, root: &Path, cfg: &ResolvedConfig) -> WtResult<u64> {
    let plan =
        crate::ops_trash::inspect_worktree_before_trash(repo, root, &cfg.hydrate_cache_paths)?;
    let mut seen = BTreeSet::new();
    let mut bytes = 0u64;
    for rel in plan.planned_evictable_dirs() {
        let dir = root.join(rel);
        for e in walkdir::WalkDir::new(&dir)
            .follow_links(false)
            .follow_root_links(false)
            .into_iter()
            .filter_entry(|e| {
                !e.metadata()
                    .is_ok_and(|m| vibe_reflink::is_symlink_or_junction(&m))
            })
        {
            let e = e.map_err(|e| WtError::io(&dir, e.into()))?;
            let p = e.path();
            let m = std::fs::symlink_metadata(p).map_err(|e| WtError::io(p, e))?;
            if !m.is_file() || vibe_reflink::is_symlink_or_junction(&m) {
                continue;
            }
            #[cfg(unix)]
            let id = {
                use std::os::unix::fs::MetadataExt;
                (m.dev(), m.ino())
            };
            #[cfg(windows)]
            let Some(id) = super::df::file_identity(p) else {
                continue;
            };
            #[cfg(not(any(unix, windows)))]
            let id = p.to_owned();
            if seen.insert(id) {
                bytes = bytes.saturating_add(m.len());
            }
        }
    }
    Ok(bytes)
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

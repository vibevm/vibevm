//! Inspection and orchestration operations: `vwt list`, `vwt df`, `vwt for-each`,
//! and `vwt approvals`.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

mod approvals;
mod branch_inventory;
mod branch_snapshot;
pub use branch_inventory::{
    BranchStatusGlyph, BranchTreeInventory, BranchTreeNode, inspect_branch_tree_inventory,
};
pub use branch_snapshot::{
    BranchSnapshotEntry, BranchSnapshotEntryKind, BranchSnapshotFile, BranchSnapshotListing,
    list_branch_snapshot_dir, read_branch_snapshot_file,
};
mod quick_preview;
pub use quick_preview::{PlaceQuickPreview, QuickPreviewCommit, inspect_place_quick_preview};
pub mod build_owner;
pub mod leaks;
pub use build_owner::{
    BuildOwnerKind, BuildOwnerSummary, detect_build_owner_readonly, detect_rustc_drift_readonly,
};
pub use leaks::{LeakClass, LeakFinding, detect_leaks_readonly};
mod df;
#[cfg(windows)]
pub(crate) use df::file_identity;
mod doctor;
mod extra;
mod for_each_io;
pub(crate) use doctor::{run_doctor, storage_report};

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use vibe_reflink::LinkMode;

use crate::config::{CliConfigOverrides, ResolvedConfig};
use crate::env::WtEnv;
use crate::error::WtResult;
use crate::git::integration::{IntegrationReason, check_branch_integration};
use crate::git::{RepoContext, canonicalize_with_parents};
use crate::ops_remove::gates::{dirty_files_porcelain_z, is_main_worktree};
use crate::slots::{RepoRegistry, SlotAllocator};

pub use approvals::{
    ApprovalsAction, ApprovalsReport, run_approvals, run_approvals_with_consent,
    run_approvals_with_io, run_revoke_approvals,
};
pub use extra::{
    DfEntry, DfExternalTarget, DfReport, ForEachEntryResult, ForEachReport, run_df, run_for_each,
    run_for_each_with_capture, run_for_each_with_output,
};

/// Three-state JSON value distinguishing omitted (`Absent`), explicit JSON
/// `null` (`Null`), and a known value (`Known(T)`).
///
/// ```
/// use vibe_wt::ops_inspect::Tri;
///
/// assert!(Tri::<u32>::Absent.is_absent());
/// assert_eq!(serde_json::to_string(&Tri::<u32>::Null).unwrap(), "null");
/// assert_eq!(serde_json::to_string(&Tri::Known(7u32)).unwrap(), "7");
/// ```
#[derive(Debug, Default, Clone, PartialEq, Eq)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub enum Tri<T> {
    /// Field was not computed / is not applicable (omitted in JSON).
    #[default]
    Absent,
    /// Field was evaluated and explicitly has no value (serialized as `null`).
    Null,
    /// Field has a known concrete value.
    Known(T),
}

impl<T> Tri<T> {
    /// Return `true` when this value is [`Tri::Absent`].
    ///
    /// ```
    /// use vibe_wt::ops_inspect::Tri;
    ///
    /// assert!(Tri::<bool>::Absent.is_absent());
    /// assert!(!Tri::<bool>::Null.is_absent());
    /// assert!(!Tri::Known(true).is_absent());
    /// ```
    #[must_use]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub const fn is_absent(&self) -> bool {
        matches!(self, Self::Absent)
    }

    /// Extract the inner reference if [`Tri::Known`].
    ///
    /// ```
    /// use vibe_wt::ops_inspect::Tri;
    ///
    /// assert_eq!(Tri::Known(42).as_known(), Some(&42));
    /// assert_eq!(Tri::<i32>::Null.as_known(), None);
    /// ```
    #[must_use]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub const fn as_known(&self) -> Option<&T> {
        match self {
            Self::Known(v) => Some(v),
            Self::Absent | Self::Null => None,
        }
    }
}

impl<T: Serialize> Serialize for Tri<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Absent | Self::Null => serializer.serialize_none(),
            Self::Known(v) => v.serialize(serializer),
        }
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Tri<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let opt = Option::<T>::deserialize(deserializer)?;
        Ok(match opt {
            Some(v) => Self::Known(v),
            None => Self::Null,
        })
    }
}

/// Single worktree row emitted by `vwt list`.
///
/// ```
/// use std::path::PathBuf;
/// use vibe_reflink::LinkMode;
/// use vibe_wt::ops_inspect::{Tri, WorktreeListEntry};
///
/// let row = WorktreeListEntry {
///     repo_name: "demo".into(),
///     repo_root: PathBuf::from("/ws/demo"),
///     path: PathBuf::from("/ws/demo"),
///     branch: Some("main".into()),
///     head: Some("deadbeef".into()),
///     base_branch: "main".into(),
///     is_primary: true,
///     is_current: true,
///     is_locked: false,
///     is_detached: false,
///     slot: Tri::Known(0),
///     dirty: Tri::Known(false),
///     ahead: Tri::Absent,
///     behind: Tri::Absent,
///     integration: Tri::Absent,
///     link_mode: LinkMode::Auto,sleeping:false,lifetime_policy:"manual".into(),lifetime_expired:false,
/// };
/// let json = serde_json::to_string(&row).unwrap();
/// assert!(!json.contains("\"ahead\""));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct WorktreeListEntry {
    #[serde(default)]
    pub sleeping: bool,
    #[serde(default)]
    pub lifetime_policy: String,
    #[serde(default)]
    pub lifetime_expired: bool,
    /// Repository short name.
    pub repo_name: String,
    /// Repository root directory.
    pub repo_root: PathBuf,
    /// Worktree directory path.
    pub path: PathBuf,
    /// Checked-out branch name, if attached.
    pub branch: Option<String>,
    /// Commit OID at HEAD, if present.
    pub head: Option<String>,
    /// Resolved default/base branch name.
    pub base_branch: String,
    /// Whether this worktree is the primary worktree.
    pub is_primary: bool,
    /// Whether this worktree matches the caller's working directory.
    pub is_current: bool,
    /// Whether the worktree is locked on disk.
    pub is_locked: bool,
    /// Whether HEAD is detached.
    pub is_detached: bool,
    /// Allocated monotonic `VWT_SLOT`.
    #[serde(default, skip_serializing_if = "Tri::is_absent")]
    pub slot: Tri<u32>,
    /// Working tree dirtiness.
    #[serde(default, skip_serializing_if = "Tri::is_absent")]
    pub dirty: Tri<bool>,
    /// Commits ahead of `base_branch`.
    #[serde(default, skip_serializing_if = "Tri::is_absent")]
    pub ahead: Tri<usize>,
    /// Commits behind `base_branch`.
    #[serde(default, skip_serializing_if = "Tri::is_absent")]
    pub behind: Tri<usize>,
    /// 6-tier integration status (`Known` = integrated, `Null` = unmerged, `Absent` = N/A).
    #[serde(default, skip_serializing_if = "Tri::is_absent")]
    pub integration: Tri<IntegrationReason>,
    /// Effective default link mode configured for this worktree.
    pub link_mode: LinkMode,
}

/// Aggregated report returned by [`run_list`].
///
/// ```
/// use vibe_wt::ops_inspect::ListReport;
///
/// let report = ListReport::default();
/// assert!(report.worktrees.is_empty());
/// ```
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct ListReport {
    /// Whether `--all` multi-repo aggregation was requested.
    pub all_repos: bool,
    /// Collected worktree rows.
    pub worktrees: Vec<WorktreeListEntry>,
}

/// Collect worktree status for the current repository or all registered repositories (`all = true`).
///
/// ```
/// use std::process::Command;
/// use vibe_wt::env::WtEnv;
/// use vibe_wt::ops_inspect::run_list;
///
/// let dir = tempfile::tempdir().unwrap();
/// assert!(Command::new("git").args(["init", "-q", "-b", "main"]).current_dir(dir.path()).status().unwrap().success());
/// assert!(Command::new("git").args(["config", "user.email", "t@example.com"]).current_dir(dir.path()).status().unwrap().success());
/// assert!(Command::new("git").args(["config", "user.name", "Tester"]).current_dir(dir.path()).status().unwrap().success());
/// assert!(Command::new("git").args(["commit", "--allow-empty", "-m", "init", "-q"]).current_dir(dir.path()).status().unwrap().success());
/// let report = run_list(dir.path(), &WtEnv::empty(), false).unwrap();
/// assert_eq!(report.worktrees.len(), 1);
/// assert_eq!(report.worktrees[0].branch.as_deref(), Some("main"));
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn run_list(cwd: &Path, env: &WtEnv, all: bool) -> WtResult<ListReport> {
    crate::git::audit::without_preview_writes(|| run_list_inner(cwd, env, all))
}
fn run_list_inner(cwd: &Path, env: &WtEnv, all: bool) -> WtResult<ListReport> {
    let repos = resolve_target_repos(cwd, env, all)?;
    let mut rows = Vec::new();
    let canon_cwd = canonicalize_with_parents(cwd);

    for repo in repos {
        let default_branch = repo.default_branch_with_offline(env.offline)?.branch;
        let cfg = ResolvedConfig::load(
            &repo,
            repo.worktree_root.as_deref(),
            env,
            &CliConfigOverrides::default(),
        )?;
        let allocator = SlotAllocator::new(&repo.git_common_dir, &repo.repo_name, cfg.port_stride);
        let slot_map: BTreeMap<PathBuf, u32> = allocator
            .list_unlocked()
            .unwrap_or_default()
            .into_iter()
            .map(|r| (r.path, r.slot))
            .collect();

        let mut lifecycle = RepoLifecycleSnapshot::new(env);
        for wt in repo.list_worktrees()? {
            let is_primary = is_main_worktree(&repo, &wt.path);
            let is_current = canon_cwd == wt.path || canon_cwd.starts_with(&wt.path);
            let slot = crate::resolve_effective_port_slot(&repo, &slot_map, &wt.path)
                .map_or(Tri::Null, Tri::Known);
            let dirty = match dirty_files_porcelain_z(&repo, &wt.path) {
                Ok(files) => Tri::Known(!files.is_empty()),
                Err(_) => Tri::Absent,
            };

            let (ahead, behind, integration) = match wt.branch.as_deref() {
                Some(br) if br != default_branch => {
                    let (a, b) = ahead_behind(&repo, &default_branch, br);
                    let integ = match check_branch_integration(&repo, br, &default_branch) {
                        Ok(chk) => match chk.reason {
                            Some(r) => Tri::Known(r),
                            None => Tri::Null,
                        },
                        Err(_) => Tri::Absent,
                    };
                    (a, b, integ)
                }
                _ => (Tri::Absent, Tri::Absent, Tri::Absent),
            };

            let (sleep, s) = lifecycle.inspect(&repo, &wt, &default_branch)?;
            rows.push(WorktreeListEntry {
                sleeping: sleep.is_some(),
                lifetime_policy: s.policy,
                lifetime_expired: s.state == "expired",
                repo_name: repo.repo_name.clone(),
                repo_root: repo.repo_root.clone(),
                path: wt.path,
                branch: wt.branch,
                head: wt.head,
                base_branch: default_branch.clone(),
                is_primary,
                is_current,
                is_locked: wt.is_locked,
                is_detached: wt.is_detached,
                slot,
                dirty,
                ahead,
                behind,
                integration,
                link_mode: cfg.default_link_mode,
            });
        }
    }

    Ok(ListReport {
        all_repos: all,
        worktrees: rows,
    })
}

pub(crate) fn resolve_target_repos(
    cwd: &Path,
    env: &WtEnv,
    all: bool,
) -> WtResult<Vec<RepoContext>> {
    if !all {
        return Ok(vec![RepoContext::discover(cwd)?]);
    }
    let mut seen = BTreeSet::new();
    let mut repos = Vec::new();
    if let Ok(cur) = RepoContext::discover(cwd)
        && seen.insert(cur.git_common_dir.clone())
    {
        repos.push(cur);
    }
    if let Some(reg_path) = env.repos_registry_path()
        && let Ok(reg) = RepoRegistry::load(&reg_path)
    {
        for entry in reg.repos {
            if !entry.git_common_dir.exists() {
                continue;
            }
            let probe = if entry.repo_root.exists() {
                &entry.repo_root
            } else {
                &entry.git_common_dir
            };
            if let Ok(ctx) = RepoContext::discover(probe)
                && seen.insert(ctx.git_common_dir.clone())
            {
                repos.push(ctx);
            }
        }
    }
    Ok(repos)
}

fn ahead_behind(repo: &RepoContext, base: &str, branch: &str) -> (Tri<usize>, Tri<usize>) {
    let common = repo.git_common_dir.to_string_lossy().into_owned();
    let range = format!("{base}...{branch}");
    let Ok(out) = repo.git(
        &repo.git_common_dir,
        &[
            "--git-dir",
            &common,
            "rev-list",
            "--left-right",
            "--count",
            &range,
        ],
    ) else {
        return (Tri::Absent, Tri::Absent);
    };
    if !out.success {
        return (Tri::Absent, Tri::Absent);
    }
    let text = out.stdout_trimmed();
    let mut parts = text.split_whitespace();
    match (
        parts.next().and_then(|s| s.parse::<usize>().ok()),
        parts.next().and_then(|s| s.parse::<usize>().ok()),
    ) {
        (Some(behind), Some(ahead)) => (Tri::Known(ahead), Tri::Known(behind)),
        _ => (Tri::Absent, Tri::Absent),
    }
}

fn approvals_path(env: &WtEnv) -> WtResult<PathBuf> {
    env.approvals_path()
        .ok_or_else(|| crate::error::WtError::InvalidInput {
            field: "approvals_path".to_owned(),
            reason: "cannot resolve `approvals.toml` path without HOME or XDG_CONFIG_HOME"
                .to_owned(),
        })
}

fn project_key(cwd: &Path) -> WtResult<String> {
    Ok(RepoContext::discover(cwd)?
        .git_common_dir
        .to_string_lossy()
        .into_owned())
}

mod hints;
mod status;
pub use hints::next_step_hint;
pub(crate) use hints::quote_arg_str;
pub use status::*;

pub(crate) struct RepoLifecycleSnapshot {
    offline: WtEnv,
    now_epoch_secs: u64,
    family: Option<Option<crate::family::FamilyDocument>>,
    sleeping: Option<BTreeMap<PathBuf, crate::ops_sleep::SleepRecord>>,
    lifetimes: Option<BTreeMap<PathBuf, crate::lifetime::WorktreeLifetimeRecord>>,
}

impl RepoLifecycleSnapshot {
    pub(crate) fn new(env: &WtEnv) -> Self {
        let mut offline = env.clone();
        offline.offline = true;
        Self {
            offline,
            now_epoch_secs: crate::lifetime::now_epoch_secs(),
            family: None,
            sleeping: None,
            lifetimes: None,
        }
    }

    pub(crate) fn inspect(
        &mut self,
        repo: &RepoContext,
        wt: &crate::git::WorktreeInfo,
        base: &str,
    ) -> WtResult<(Option<crate::ops_sleep::SleepRecord>, StatusLifetimeSummary)> {
        let sleeping = match &self.sleeping {
            Some(map) => map,
            None => {
                let mut map = BTreeMap::new();
                for rec in crate::ops_sleep::read_sleep_records_readonly(&repo.git_common_dir)? {
                    map.entry(rec.worktree_path.clone()).or_insert(rec);
                }
                self.sleeping.insert(map)
            }
        };
        let canon = canonicalize_with_parents(&wt.path);
        let sleep = sleeping.get(&canon).cloned();
        if is_main_worktree(repo, &wt.path) {
            return Ok((
                sleep,
                status::summary_from_record(
                    repo,
                    &self.offline,
                    wt,
                    None,
                    base,
                    self.now_epoch_secs,
                )?,
            ));
        }
        let lifetimes = match &self.lifetimes {
            Some(map) => map,
            None => {
                let mut map = BTreeMap::new();
                for rec in crate::lifetime::read_lifetimes_readonly(&repo.git_common_dir)? {
                    map.entry(rec.worktree_path.clone()).or_insert(rec);
                }
                self.lifetimes.insert(map)
            }
        };
        let rec = lifetimes.get(&canon);
        let target = if rec
            .as_ref()
            .is_some_and(|r| matches!(r.policy, crate::lifetime::LifetimePolicy::Merged))
        {
            let doc = self.family.get_or_insert_with(|| {
                crate::family::overlay_live_inventory(&crate::family::FamilyStore::new(
                    &repo.git_common_dir,
                ))
                .ok()
            });
            doc.as_ref()
                .and_then(|d| {
                    crate::family::merge_target::omitted_in_doc(repo, d, &wt.path, base, true).ok()
                })
                .unwrap_or_else(|| base.into())
        } else {
            base.into()
        };
        Ok((
            sleep,
            status::summary_from_record(
                repo,
                &self.offline,
                wt,
                rec,
                &target,
                self.now_epoch_secs,
            )?,
        ))
    }
}

#[cfg(test)]
mod lifecycle_snapshot_tests;

mod fanout;
mod fanout_baseline;
pub use fanout::*;
pub use fanout_baseline::*;

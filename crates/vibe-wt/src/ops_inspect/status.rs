#![deny(unsafe_code)]
use super::next_step_hint;
use crate::{
    CliConfigOverrides, RepoContext, ResolvedConfig, SlotAllocator, WtEnv, WtError, WtResult,
    family, git, ops_remove::gates,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
};

/// Checked-out branch and pinned commit, when available.
/// ```
/// let _ = vibe_wt::ops_inspect::StatusBranchState::default();
/// ```
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub enum StatusBranchState {
    #[default]
    None,
    Attached {
        branch: String,
        head_oid: String,
    },
    Detached {
        head_oid: String,
    },
    Unborn {
        branch: String,
    },
}
/// A filtered checkout is never assumed clean.
/// ```
/// let _ = vibe_wt::ops_inspect::StatusDirtyState::default();
/// ```
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub enum StatusDirtyState {
    #[default]
    Clean,
    Dirty {
        count: usize,
        sample: Vec<String>,
    },
    Unknown {
        reason: String,
    },
}
/// Active holder, without lease ownership evidence.
/// ```
/// let _ = vibe_wt::ops_inspect::StatusLeaseSummary::default();
/// ```
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct StatusLeaseSummary {
    pub agent: String,
    pub pid: u32,
    pub acquired_at_epoch_secs: u64,
}
/// Recorded hook state; no liveness inference.
/// ```
/// let _ = vibe_wt::ops_inspect::StatusHooksSummary::default();
/// ```
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct StatusHooksSummary {
    pub active_recorded_count: usize,
    pub latest_run_id: Option<String>,
    pub latest_state: Option<String>,
}
/// Repository trash ledger totals.
/// ```
/// let _ = vibe_wt::ops_inspect::StatusTrashSummary::default();
/// ```
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct StatusTrashSummary {
    pub ready_entries: usize,
    pub preserved_outside_git_files: u64,
    pub evicted_cache_bytes: u64,
}
/// Read-only snapshot for the selected checkout.
/// ```
/// let _ = vibe_wt::ops_inspect::StatusReport::default();
/// ```
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct StatusReport {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_fanout: Option<super::AgentFanoutSummary>,
    #[serde(skip)]
    pub unambiguous_selector: Option<String>,
    #[serde(default)]
    pub lifetime: Option<StatusLifetimeSummary>,
    #[serde(default)]
    pub sleeping: bool,
    #[serde(default)]
    pub sleep_reclaimed_bytes: u64,
    #[serde(default)]
    pub sleep_reclaimable_bytes: u64,
    #[serde(default)]
    pub build_owner: Option<super::BuildOwnerSummary>,
    #[serde(default)]
    pub unreleased_resources_count: usize,
    pub in_repository: bool,
    pub repo_name: Option<String>,
    pub caller_worktree_path: Option<PathBuf>,
    pub worktree_path: Option<PathBuf>,
    pub is_selected_current: bool,
    pub is_primary: bool,
    pub slot: Option<u32>,
    pub branch_state: StatusBranchState,
    pub family_node_id: Option<String>,
    pub family_parent_branch: Option<String>,
    pub family_children_count: usize,
    pub effective_target: Option<String>,
    pub effective_target_ref: Option<String>,
    pub ahead_of_target: usize,
    pub behind_target: usize,
    pub integrated_into_target: bool,
    pub dirty_state: StatusDirtyState,
    pub git_operation_in_progress: Option<String>,
    pub active_lease: Option<StatusLeaseSummary>,
    pub hooks: StatusHooksSummary,
    pub trash: StatusTrashSummary,
    pub recent_undo: Option<String>,
    pub next_step_hint: String,
}

/// Inspect a checkout without fetching, locking slots or initializing metadata.
/// ```
/// let tmp=tempfile::tempdir()?;
/// let report=vibe_wt::ops_inspect::run_status(tmp.path(),&vibe_wt::WtEnv::empty(),None)?;
/// assert!(!report.in_repository);
/// # Ok::<(),Box<dyn std::error::Error>>(())
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn run_status(cwd: &Path, env: &WtEnv, target: Option<&str>) -> WtResult<StatusReport> {
    git::audit::without_preview_writes(|| {
        let mut offline_env = env.clone();
        offline_env.offline = true;
        let mut s = inspect(cwd, &offline_env, target)?;
        s.next_step_hint = next_step_hint(&s);
        Ok(s)
    })
}
fn inspect(cwd: &Path, env: &WtEnv, target: Option<&str>) -> WtResult<StatusReport> {
    let repo = match RepoContext::discover(cwd) {
        Err(WtError::NotAGitRepo { .. }) if target.is_none() => return Ok(StatusReport::default()),
        r => r?,
    };
    let common = &repo.git_common_dir;
    let mut s = StatusReport {
        in_repository: true,
        repo_name: Some(repo.repo_name.clone()),
        caller_worktree_path: repo
            .worktree_root
            .as_deref()
            .map(git::canonicalize_with_parents),
        trash: read_trash_summary(common)?,
        recent_undo: crate::ops_journal::list_entries(common)?
            .into_iter()
            .rev()
            .find(|e| e.undoable && e.undone_at_ms.is_none())
            .map(|e| format!("{} ({})", e.summary, e.op_id)),
        ..Default::default()
    };
    if target.is_none() && repo.worktree_root.is_none() {
        return Ok(s);
    }
    let wt = crate::resolve_worktree_selector(&repo, cwd, target)?;
    let path = git::canonicalize_with_parents(&wt.path);
    s.worktree_path = Some(path.clone());
    s.agent_fanout = super::read_parent_fanout_summary_readonly(common, &path)?;
    s.is_selected_current = s.caller_worktree_path == s.worktree_path;
    s.is_primary = gates::is_main_worktree(&repo, &path);
    let default = repo.default_branch_with_offline(true)?.branch;
    let cfg = ResolvedConfig::load(&repo, Some(&path), env, &CliConfigOverrides::default())?;
    s.slot = SlotAllocator::new(common, &repo.repo_name, cfg.port_stride)
        .list_unlocked()?
        .into_iter()
        .find(|r| r.path == path)
        .map(|r| r.slot)
        .or(s.is_primary.then_some(0));
    s.branch_state = branch_state(&path)?;
    if let StatusBranchState::Attached { branch, .. } = &s.branch_state
        && !crate::is_node_id_token(crate::selector::strip_trailing_seps(branch))
        && !branch.starts_with("id:")
        && !branch.starts_with("path:")
        && !matches!(branch.as_str(), "@" | "^" | "-")
        && crate::resolve_worktree_selector(&repo, cwd, Some(branch))
            .is_ok_and(|w| git::canonicalize_with_parents(&w.path) == path)
    {
        s.unambiguous_selector = Some(branch.clone());
    }
    s.git_operation_in_progress =
        gates::git_operation_in_progress(&gates::resolve_worktree_git_dir(&repo, &path)?)
            .map(str::to_owned);
    s.dirty_state = if git::worktree_has_active_clean_filter(&path)? {
        StatusDirtyState::Unknown {
            reason: "external Git filter configured".into(),
        }
    } else {
        let files = gates::dirty_files_porcelain_z(&repo, &path)?;
        if files.is_empty() {
            StatusDirtyState::Clean
        } else {
            StatusDirtyState::Dirty {
                count: files.len(),
                sample: files.into_iter().take(5).collect(),
            }
        }
    };
    family_target(&repo, &path, default.clone(), &mut s)?;
    s.lifetime = Some(summary(
        &repo,
        env,
        &wt,
        s.effective_target.as_deref().unwrap_or(&default),
    )?);
    if let Some(r) = crate::ops_sleep::inspect_sleep_readonly(common, &path)? {
        s.sleeping = true;
        s.sleep_reclaimed_bytes = r.reclaimed_bytes;
    } else {
        s.sleep_reclaimable_bytes =
            crate::ops_sleep::estimate_awake_sleep_reclaimable_bytes_readonly(
                &repo,
                &path,
                &cfg.hydrate_cache_paths,
            )
            .unwrap_or_default();
    }
    s.build_owner = Some(super::detect_build_owner_readonly(&path, env));
    s.unreleased_resources_count =
        crate::hooks::unreleased::list_unreleased_readonly(common)?.len();
    if let Some((r, true)) = crate::lease::inspect_worktree_lease_readonly(common, &path)? {
        s.active_lease = Some(StatusLeaseSummary {
            agent: r.agent,
            pid: r.pid,
            acquired_at_epoch_secs: r.acquired_at_epoch_secs,
        });
    }
    s.hooks = read_worktree_hooks_readonly(common, &path)?;
    Ok(s)
}
fn invalid(reason: &str) -> WtError {
    WtError::InvalidInput {
        field: "status".into(),
        reason: reason.into(),
    }
}
fn probe(path: &Path, args: &[&str], allow_missing: bool) -> WtResult<Option<String>> {
    let mut flags = vec!["--no-optional-locks"];
    flags.extend_from_slice(args);
    let out = git::run_git(
        path,
        &flags,
        &[("GIT_OPTIONAL_LOCKS", OsStr::new("0"))],
        None,
    )?;
    if out.success {
        Ok(Some(out.stdout_trimmed()))
    } else if allow_missing && out.status_code == Some(1) {
        Ok(None)
    } else {
        Err(WtError::Git {
            args: args.join(" "),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
            code: out.status_code,
        })
    }
}
fn symbolic(path: &Path) -> WtResult<Option<String>> {
    Ok(probe(path, &["symbolic-ref", "-q", "HEAD"], true)?
        .and_then(|r| r.strip_prefix("refs/heads/").map(str::to_owned)))
}
fn branch_state(path: &Path) -> WtResult<StatusBranchState> {
    let name = symbolic(path)?;
    let oid = probe(path, &["rev-parse", "--verify", "-q", "HEAD"], true)?;
    Ok(match (name, oid) {
        (Some(branch), Some(head_oid)) => StatusBranchState::Attached { branch, head_oid },
        (None, Some(head_oid)) => StatusBranchState::Detached { head_oid },
        (Some(branch), None) => StatusBranchState::Unborn { branch },
        (None, None) => StatusBranchState::None,
    })
}
fn family_target(
    repo: &RepoContext,
    path: &Path,
    default: String,
    s: &mut StatusReport,
) -> WtResult<()> {
    let doc = family::overlay_live_inventory(&family::FamilyStore::new(&repo.git_common_dir))?;
    let n = family::merge_target::at_path(&doc, path)?;
    s.family_node_id = Some(n.id.clone());
    s.family_children_count = family::render::children(&doc, Some(&n.id)).len();
    s.family_parent_branch = n
        .parent_id
        .as_ref()
        .and_then(|id| doc.nodes.get(id))
        .and_then(|p| p.branch.clone());
    if s.is_primary {
        return Ok(());
    }
    let mut target = default;
    for p in family::render::lineage(&doc, n).into_iter().rev().skip(1) {
        if let Some(b) = &p.branch
            && symbolic(Path::new(&p.path))?.as_ref() == Some(b)
            && crate::branch_oid(repo, b).is_ok()
        {
            target = b.clone();
            break;
        }
    }
    s.effective_target = Some(target.clone());
    let (head, oid) = match &s.branch_state {
        StatusBranchState::None | StatusBranchState::Unborn { .. } => return Ok(()),
        StatusBranchState::Attached { branch, head_oid } => {
            let chk = git::integration::check_branch_integration(repo, branch, &target)?;
            s.effective_target_ref = Some(chk.target_ref.clone());
            if branch == &target && chk.target_ref == format!("refs/heads/{target}") {
                return Ok(());
            }
            s.integrated_into_target = chk.is_integrated();
            (head_oid, chk.target_oid)
        }
        StatusBranchState::Detached { head_oid } => {
            let (name, oid) = git::integration::resolve_effective_target(repo, &target)?;
            s.effective_target_ref = Some(name);
            s.integrated_into_target = head_oid == &oid
                || probe(path, &["merge-base", "--is-ancestor", head_oid, &oid], true)?.is_some();
            (head_oid, oid)
        }
    };
    // Counts must compare the exact target commit used by the integration proof.
    let counts = probe(
        path,
        &[
            "rev-list",
            "--left-right",
            "--count",
            &format!("{oid}...{head}"),
        ],
        false,
    )?
    .unwrap_or_default();
    let mut fields = counts.split_whitespace();
    let mut count = || {
        fields
            .next()
            .and_then(|v| v.parse().ok())
            .ok_or_else(|| invalid("invalid rev-list counts"))
    };
    s.behind_target = count()?;
    s.ahead_of_target = count()?;
    Ok(())
}
fn read_trash_summary(common: &Path) -> WtResult<StatusTrashSummary> {
    let rows = crate::ops_trash::trash_status(common)?;
    let entries = rows
        .as_array()
        .ok_or_else(|| invalid("invalid trash ledger"))?;
    let sum = |key: &str| {
        entries
            .iter()
            .filter_map(|v| v[key].as_u64())
            .fold(0u64, u64::saturating_add)
    };
    Ok(StatusTrashSummary {
        ready_entries: entries.len(),
        preserved_outside_git_files: sum("preserved_outside_git_total"),
        evicted_cache_bytes: sum("evicted_cache_bytes"),
    })
}
#[derive(Deserialize)]
struct Index {
    schema: u8,
    worktrees: BTreeMap<String, Row>,
}
#[derive(Deserialize)]
struct Row {
    latest: String,
    active: Vec<String>,
    state: String,
}
#[derive(Deserialize)]
struct Run {
    run_id: String,
    worktree: String,
    state: String,
}
fn plain(path: &Path, directory: bool) -> WtResult<bool> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(WtError::io(path, e)),
        Ok(m)
            if vibe_reflink::is_symlink_or_junction(&m)
                || if directory { !m.is_dir() } else { !m.is_file() } =>
        {
            Err(invalid("linked or invalid hook ledger path"))
        }
        Ok(_) => Ok(true),
    }
}
fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> WtResult<T> {
    let bytes = fs::read(path).map_err(|e| WtError::io(path, e))?;
    serde_json::from_slice(&bytes).map_err(|_| invalid("invalid hook ledger JSON"))
}
fn read_worktree_hooks_readonly(common: &Path, path: &Path) -> WtResult<StatusHooksSummary> {
    let vwt = common.join("vwt");
    let hooks = vwt.join("hooks");
    let index = hooks.join("index.json");
    if !plain(&vwt, true)? || !plain(&hooks, true)? || !plain(&index, false)? {
        return Ok(Default::default());
    }
    let idx: Index = read_json(&index)?;
    if idx.schema != 1 {
        return Err(invalid("unsupported hook index"));
    }
    let key = path.to_string_lossy();
    let Some(row) = idx.worktrees.get(key.as_ref()) else {
        return Ok(Default::default());
    };
    let id = &row.latest;
    if id.len() != 20
        || !id.starts_with("run-")
        || !id[4..].bytes().all(|b| b.is_ascii_alphanumeric())
        || row.active.iter().any(|a| a != id)
    {
        return Err(invalid("invalid hook run identifier"));
    }
    let runs = hooks.join("runs");
    let dir = runs.join(id);
    let file = dir.join("status.json");
    if !plain(&runs, true)? || !plain(&dir, true)? || !plain(&file, false)? {
        return Err(invalid("missing hook run status"));
    }
    let run: Run = read_json(&file)?;
    if run.worktree != key || run.run_id != *id || run.state != row.state {
        return Err(invalid("hook status does not match index"));
    }
    Ok(StatusHooksSummary {
        active_recorded_count: row.active.len(),
        latest_run_id: Some(run.run_id),
        latest_state: Some(run.state),
    })
}

/// Policy and offline evaluation for a checkout.
/// ```
/// let _:Option<vibe_wt::ops_inspect::StatusLifetimeSummary>=None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct StatusLifetimeSummary {
    pub policy: String,
    pub state: String,
    pub detail: String,
}
pub(crate) fn summary(
    repo: &RepoContext,
    env: &WtEnv,
    wt: &crate::git::WorktreeInfo,
    target: &str,
) -> WtResult<StatusLifetimeSummary> {
    use crate::lifetime::*;
    let (policy, state, detail) =
        match evaluate_worktree_lifetime(repo, env, wt, target, now_epoch_secs())? {
            LifetimeEvalStatus::Expired { policy, reason } => (policy, "expired", reason),
            LifetimeEvalStatus::Active { policy, summary } => (policy, "active", summary),
            LifetimeEvalStatus::UnknownOffline { policy, summary } => (policy, "offline", summary),
        };
    Ok(StatusLifetimeSummary {
        policy: policy.to_string(),
        state: state.into(),
        detail,
    })
}
pub(crate) fn summary_from_record(
    repo: &RepoContext,
    env: &WtEnv,
    wt: &crate::git::WorktreeInfo,
    rec: Option<&crate::lifetime::WorktreeLifetimeRecord>,
    target: &str,
    now_epoch_secs: u64,
) -> WtResult<StatusLifetimeSummary> {
    use crate::lifetime::{LifetimeEvalStatus, evaluate_loaded_worktree_lifetime};
    let (policy, state, detail) = match evaluate_loaded_worktree_lifetime(
        repo,
        env,
        wt,
        rec,
        target,
        now_epoch_secs,
        None,
        None,
        None,
    )? {
        LifetimeEvalStatus::Expired { policy, reason } => (policy, "expired", reason),
        LifetimeEvalStatus::Active { policy, summary } => (policy, "active", summary),
        LifetimeEvalStatus::UnknownOffline { policy, summary } => (policy, "offline", summary),
    };
    Ok(StatusLifetimeSummary {
        policy: policy.to_string(),
        state: state.into(),
        detail,
    })
}
/// Change one policy under endpoint serialization.
/// ```
/// let _=vibe_wt::ops_inspect::run_status_set_until;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn run_status_set_until(
    cwd: &Path,
    env: &WtEnv,
    target: Option<&str>,
    until: &str,
) -> WtResult<StatusReport> {
    use crate::{lease::*, lifetime::*};
    let policy = LifetimePolicy::parse(until)?;
    let repo = RepoContext::discover(cwd)?;
    let wt = crate::resolve_worktree_selector(&repo, cwd, target)?;
    if gates::is_main_worktree(&repo, &wt.path) && policy != LifetimePolicy::Manual {
        return Err(invalid("primary worktree lifetime must be manual"));
    }
    let common = &repo.git_common_dir;
    let _guard = acquire_owner_serialized_lease_guard(
        common,
        &wt.path,
        env,
        OWNER_SYNC_WAIT,
        "retry after agent exits",
    )?;
    let current = crate::resolve_worktree_selector(&repo, cwd, target)?;
    if current.path != wt.path || current.branch != wt.branch {
        return Err(invalid("checkout changed while setting lifetime"));
    }
    let number = wt
        .branch
        .as_deref()
        .and_then(|b| b.strip_prefix("pr/"))
        .and_then(|n| n.parse().ok());
    set_worktree_lifetime(
        common,
        &wt.path,
        policy.with_review_number(number),
        now_epoch_secs(),
    )?;
    run_status(cwd, env, target)
}

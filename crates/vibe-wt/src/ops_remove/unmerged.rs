#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
);
use super::*;
use crate::{family::FamilyDocument, git::integration::IntegrationCheck, ops_trash::*};

pub(crate) fn refuse_current_worktrees(cwd: &Path, roots: &[PathBuf]) -> WtResult<()> {
    let process = std::env::current_dir().map_err(|e| WtError::io(cwd, e))?;
    let effective = cwd.canonicalize().map_err(|e| WtError::io(cwd, e))?;
    let process = process
        .canonicalize()
        .map_err(|e| WtError::io(&process, e))?;
    for root in roots {
        let root = root.canonicalize().map_err(|e| WtError::io(root, e))?;
        if effective.starts_with(&root) || process.starts_with(&root) {
            return Err(WtError::SafetyGate {
                gate: "current-worktree".into(),
                path: root,
                reason: "cannot remove the current worktree; change directory outside it first"
                    .into(),
            });
        }
    }
    Ok(())
}
/// Local evidence and recovery commands for a retained branch.
/// ```
/// let _ = std::mem::size_of::<vibe_wt::ops_remove::UnmergedBranchNotice>();
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct UnmergedBranchNotice {
    pub branch: String,
    pub target_branch: String,
    pub unmerged_commits: u64,
    pub remote_status: String,
    pub reopen_command: String,
    pub delete_command: String,
}
pub(crate) fn resolve_remove_integration_target(
    repo: &RepoContext,
    doc: &FamilyDocument,
    path: &Path,
    pin: Option<&str>,
    default: &str,
) -> String {
    if let Some(b) = pin {
        return b.into();
    }
    crate::family::merge_target::omitted_in_doc(repo, doc, path, default, true)
        .unwrap_or_else(|_| default.into())
}
pub(crate) fn notice(
    repo: &RepoContext,
    proof: &IntegrationCheck,
    target: &str,
    force: bool,
) -> WtResult<Option<UnmergedBranchNotice>> {
    if force || proof.commits_reachable() {
        return Ok(None);
    }
    let branch = &proof.branch;
    let tip = proof
        .source_oid
        .as_deref()
        .ok_or_else(|| WtError::SafetyGate {
            gate: "branch-delete".into(),
            path: repo.git_common_dir.clone(),
            reason: "missing proven tip".into(),
        })?;
    let c = &repo.git_common_dir;
    let dir = &c.to_string_lossy();
    let count = |base: &str| -> WtResult<u64> {
        let range = format!("{base}..{tip}");
        repo.git_checked(c, &["--git-dir", dir, "rev-list", "--count", &range])?
            .parse()
            .map_err(|_| WtError::InvalidInput {
                field: "rev-list".into(),
                reason: "invalid commit count".into(),
            })
    };
    let name = format!("refs/heads/{branch}");
    let fmt = "--format=%(upstream:short)";
    let mut short = repo.git_checked(c, &["--git-dir", dir, "for-each-ref", fmt, &name])?;
    if short.is_empty() {
        short = format!("origin/{branch}")
    }
    let remote_status =
        match crate::ops_merge::resolve_ref_commit(repo, &format!("refs/remotes/{short}"))? {
            None => "no local tracking ref; push status unknown".into(),
            Some(remote) if remote == tip || crate::ops_merge::is_ancestor(repo, tip, &remote)? => {
                format!("pushed to {short} (local tracking ref)")
            }
            Some(remote) => {
                let n = count(&remote)?;
                format!(
                    "{} {} not pushed to {short} (local tracking ref)",
                    n,
                    if n == 1 { "commit" } else { "commits" }
                )
            }
        };
    Ok(Some(UnmergedBranchNotice {
        branch: branch.clone(),
        target_branch: target.into(),
        unmerged_commits: count(&proof.target_oid)?.max(1),
        remote_status,
        reopen_command: format!("vwt switch {branch}"),
        delete_command: format!("git branch -D {branch}"),
    }))
}
pub(crate) fn read_bare_head_branch_ref(repo: &RepoContext) -> WtResult<Option<String>> {
    if !repo.is_bare {
        return Ok(None);
    }
    let c = &repo.git_common_dir;
    let dir = &c.to_string_lossy();
    let out = repo.git(c, &["--git-dir", dir, "symbolic-ref", "-q", "HEAD"])?;
    if out.success {
        Ok(Some(out.stdout_trimmed()))
    } else if out.status_code == Some(1) {
        Ok(None)
    } else {
        Err(WtError::Git {
            args: "symbolic-ref -q HEAD".into(),
            stderr: String::from_utf8_lossy(&out.stderr).trim().into(),
            code: out.status_code,
        })
    }
}
pub(crate) fn collect_configured_hydrate_paths(cfg: &ResolvedConfig) -> Vec<String> {
    cfg.hydrate
        .iter()
        .map(|r| r.path.clone())
        .chain(cfg.hydrate_cache_paths.iter().cloned())
        .collect()
}
pub(crate) fn resolve_slot_for_hooks(
    repo: &RepoContext,
    cfg: &ResolvedConfig,
    path: &Path,
) -> WtResult<(Option<u32>, Option<u32>)> {
    let slot = SlotAllocator::new(&repo.git_common_dir, &repo.repo_name, cfg.port_stride)
        .list_unlocked()?
        .iter()
        .find(|r| r.path == path)
        .map(|r| r.slot)
        .or_else(|| (!repo.is_bare && is_main_worktree(repo, path)).then_some(0));
    Ok((
        slot,
        slot.map(|s| s.saturating_mul(u32::from(cfg.port_stride))),
    ))
}
pub(super) fn drain_staged_trash(
    common: &Path,
    staged: &StagedTrash,
    immediate: bool,
    deferred: bool,
    foreground: bool,
) -> WtResult<bool> {
    let placeholder = staged.placeholder_path.as_deref();
    if deferred {
        if !spawn_background_drain(common, placeholder)? {
            eprintln!("Trash queued; run vwt trash empty to drain it.");
        }
        return Ok(false);
    }
    if immediate || foreground || !spawn_background_drain(common, placeholder)? {
        drain_trash_with_placeholder(common, true, placeholder)?;
        if immediate
            && staged
                .staged_path
                .try_exists()
                .map_err(|e| WtError::io(&staged.staged_path, e))?
        {
            return Err(WtError::SafetyGate {
                gate: "trash-purge".into(),
                path: staged.staged_path.clone(),
                reason: "immediate purge could not delete staged trash payload".into(),
            });
        }
        return Ok(true);
    }
    Ok(false)
}
#[allow(clippy::too_many_arguments)]
pub(crate) fn remove_worktree_from_merge(
    repo: &RepoContext,
    cwd: &Path,
    env: &WtEnv,
    cfg: &ResolvedConfig,
    target_wt: &WorktreeInfo,
    opts: &RemoveOptions,
    approved: &ApprovedHookPlan,
    purge_now: bool,
    already_leased_path: &Path,
    preapproved_resources: &[crate::hooks::resources::ApprovedResourcePlan],
) -> WtResult<RemoveReport> {
    crate::family::remove_exec::run_with_options(
        repo,
        cwd,
        env,
        cfg,
        target_wt,
        opts,
        approved,
        None,
        purge_now,
        Some(already_leased_path),
        Some(preapproved_resources),
        None,
    )
}
pub(super) fn stage_options(
    repo: &RepoContext,
    env: &WtEnv,
    cfg: &ResolvedConfig,
    canon_wt: &Path,
    purge_now: bool,
) -> WtResult<TrashStageOptions> {
    let head_oid = Some(repo.git_checked(canon_wt, &["rev-parse", "--verify", "HEAD"])?);
    let secs = crate::config::load_user_prefs(env)?.trash_retention_secs;
    let immediate = purge_now || secs == 0;
    let retention = (!immediate).then(|| std::time::Duration::from_secs(secs));
    let plan = retention
        .map(|_| inspect_worktree_before_trash(repo, canon_wt, &cfg.hydrate_cache_paths))
        .transpose()?;
    Ok(TrashStageOptions {
        head_oid,
        retention,
        plan,
        ..Default::default()
    })
}
pub(crate) fn fallback_cd_target(
    repo: &RepoContext,
    removed_wt: &Path,
    default_branch: &str,
) -> PathBuf {
    if let Ok(wts) = repo.list_worktrees() {
        if let Some(def_wt) = wts
            .iter()
            .find(|w| w.branch.as_deref() == Some(default_branch) && w.path != removed_wt)
        {
            return def_wt.path.clone();
        }
        if let Some(other) = wts.iter().find(|w| w.path != removed_wt) {
            return other.path.clone();
        }
    }
    repo.repo_root.clone()
}

pub(crate) fn load_approvals(env: &WtEnv) -> WtResult<ApprovalsStore> {
    match env.approvals_path() {
        Some(path) => ApprovalsStore::load(&path),
        None => Ok(ApprovalsStore::default()),
    }
}

pub(crate) fn encode_backup_branch(branch: &str) -> String {
    if branch == "promote" {
        return "%70romote".into();
    }
    let mut out = String::new();
    for b in branch.bytes() {
        if b.is_ascii_alphanumeric() || b"_-".contains(&b) {
            out.push(b as char)
        } else {
            out.push_str(&format!("%{b:02X}"))
        }
    }
    out
}
pub(crate) fn format_unified_backup_ref(branch: &str) -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    format!(
        "refs/vwt/backup/{}/{}-{}-{}",
        encode_backup_branch(branch),
        chrono::Utc::now().format("%Y%m%dT%H%M%S.%9fZ"),
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    )
}
pub(crate) fn preview_unified_backup_ref_name(branch: &str) -> String {
    format!("refs/vwt/backup/{}/dry-run", encode_backup_branch(branch))
}
/// A link with no eligible replacement in the surviving parent.
/// ```
/// let _ = std::mem::size_of::<vibe_wt::ops_remove::ReparentMissingNotice>();
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct ReparentMissingNotice {
    pub child_worktree_path: PathBuf,
    pub child_branch: Option<String>,
    pub rel_path: String,
    pub reason: String,
    pub remedy: String,
}
/// Recovery information for one removed checkout.
/// ```
/// let _ = std::mem::size_of::<vibe_wt::ops_remove::RemovedNodeSummary>();
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct RemovedNodeSummary {
    #[serde(default)]
    pub node_id: Option<String>,
    #[serde(default)]
    pub parent_id: Option<String>,
    #[serde(default)]
    pub reparented_children: Vec<(String, Option<String>)>,
    pub worktree_path: PathBuf,
    pub branch: Option<String>,
    #[serde(default)]
    pub head_oid: Option<String>,
    pub branch_deleted: bool,
    pub backup_ref: Option<String>,
    #[serde(default)]
    pub unmerged_branch: Option<UnmergedBranchNotice>,
    pub reclaimed_slot: Option<u32>,
    #[serde(default)]
    pub trash_id: Option<String>,
    pub purged_immediately: bool,
    #[serde(default)]
    pub retain_until_epoch_secs: Option<u64>,
    #[serde(default)]
    pub preserved_outside_git: Vec<String>,
    #[serde(default)]
    pub created_from_oid: Option<String>,
    #[serde(default)]
    pub transfer_mode: Option<crate::family::TransferMode>,
}

pub(crate) fn resolve_remove_target(
    repo: &RepoContext,
    cwd: &Path,
    target: Option<&str>,
) -> WtResult<WorktreeInfo> {
    crate::resolve_worktree_selector(repo, cwd, target)
}

pub(crate) struct PreStageAutocleanCheck {
    pub(crate) canon_wt: PathBuf,
    pub(crate) repo: RepoContext,
    pub(crate) env: WtEnv,
    pub(crate) baseline: crate::ops_inspect::AgentLaunchBaseline,
    pub(crate) child_place_id: Option<String>,
}
thread_local! {
    static PRE_STAGE_AUTOCLEAN: std::cell::RefCell<Option<PreStageAutocleanCheck>> = const { std::cell::RefCell::new(None) };
}
pub(crate) fn with_pre_stage_autoclean<T>(
    ctx: PreStageAutocleanCheck,
    run: impl FnOnce() -> T,
) -> T {
    struct Restore(Option<PreStageAutocleanCheck>);
    impl Drop for Restore {
        fn drop(&mut self) {
            PRE_STAGE_AUTOCLEAN.with_borrow_mut(|v| *v = self.0.take());
        }
    }
    let _restore = Restore(PRE_STAGE_AUTOCLEAN.replace(Some(ctx)));
    run()
}
pub(crate) fn is_active_autoclean_for(canon_wt: &Path) -> bool {
    PRE_STAGE_AUTOCLEAN.with_borrow(|v| v.as_ref().is_some_and(|c| c.canon_wt == canon_wt))
}
pub(crate) fn verify_pre_stage_autoclean(canon_wt: &Path) -> WtResult<()> {
    PRE_STAGE_AUTOCLEAN.with_borrow(|v| {
        if let Some(c) = v.as_ref().filter(|c| c.canon_wt == canon_wt)
            && let crate::ops_inspect::UnchangedVerdict::Changed { reason } =
                crate::ops_inspect::evaluate_unchanged_for_autoclean(
                    &c.repo,
                    &c.env,
                    &c.baseline,
                    c.child_place_id.as_deref(),
                )?
        {
            return Err(WtError::SafetyGate {
                gate: "autoclean-changed-at-commit-boundary".into(),
                path: canon_wt.into(),
                reason,
            });
        }
        Ok(())
    })
}

#![deny(unsafe_code)]
//! External-worktree initialization (`vwt init`) and hydration helpers.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::HydrationStats;
use serde::{Deserialize, Serialize};
use vibe_reflink::{CapabilityCache, LinkMode};

use crate::config::{ApprovalsStore, CliConfigOverrides, ResolvedConfig};
use crate::env::WtEnv;
use crate::error::{WtError, WtResult};
use crate::git::{RepoContext, WorktreeInfo, canonicalize_with_parents};
use crate::hooks::{ApprovedHookPlan, HookContext, HookPhase, HookPlan};
use crate::hydrate::{
    ProtectionManifest, filter::discover_hydration_candidates, hydrate_protected_with_force,
    resolve_rule_mode,
};
use crate::ops_remove::gates::is_main_worktree;
use crate::slots::{RegisteredRepo, RepoRegistry, SlotAllocator};

/// Options controlling [`run_init`].
///
/// ```
/// use vibe_wt::ops_switch::InitOptions;
///
/// let opts = InitOptions::default();
/// assert!(!opts.dry_run);
/// ```
#[derive(Debug, Default, Clone, PartialEq, Eq)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct InitOptions {
    /// Override default [`LinkMode`] for hydration.
    pub link_mode: Option<LinkMode>,
    /// Explicit source worktree directory to hydrate from.
    pub from: Option<PathBuf>,
    /// Preview slot assignment and hydration candidates without writing to disk.
    pub dry_run: bool,
    /// Ephemeral one-shot hook approval (`--yes`).
    pub yes: bool,
    /// Whether stdin/stderr are attached to an interactive TTY.
    pub is_tty: bool,
}

/// Summary of a single hydrated entry emitted in [`InitReport`].
///
/// ```
/// use std::path::PathBuf;
/// use vibe_reflink::LinkMode;
/// use vibe_wt::ops_switch::InitHydratedEntry;
///
/// let entry = InitHydratedEntry {
///     rel_path: PathBuf::from(".env"),
///     mode: LinkMode::Copy,
///     files: 1,
///     bytes: 42,
/// };
/// assert_eq!(entry.files, 1);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct InitHydratedEntry {
    /// Path relative to the worktree root.
    pub rel_path: PathBuf,
    /// Effective linking strategy applied.
    pub mode: LinkMode,
    /// Number of files hydrated for this entry.
    pub files: u64,
    /// Total bytes processed by `vibe-reflink`.
    pub bytes: u64,
}

/// Structured result returned by [`run_init`].
///
/// ```
/// use std::path::PathBuf;
/// use vibe_wt::ops_switch::InitReport;
///
/// let report = InitReport {
///     worktree_path: PathBuf::from("/ws/demo.feat"),
///     branch: "feat".to_owned(),
///     base_branch: "main".to_owned(),
///     slot: 1,
///     port_offset: 100,
///     env_file: PathBuf::from("/ws/demo.feat/.env.vwt"),
///     hydrated_from: None, hydration:Default::default(),
///     hydrated_entries: Vec::new(),
///     skipped_dir_symlinks:Vec::new(),synced_source_mtimes:0,
///     dry_run: false, planned_resources:vec![],
/// };
/// assert_eq!(report.slot, 1);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct InitReport {
    #[serde(flatten)]
    pub hydration: HydrationStats,
    pub planned_resources: Vec<crate::hooks::resources::PlannedResourceCommand>,
    /// Canonical worktree directory initialized.
    pub worktree_path: PathBuf,
    /// Checked-out branch name (or `"HEAD"` if detached).
    pub branch: String,
    /// Resolved default/base branch name.
    pub base_branch: String,
    /// Monotonic `VWT_SLOT` allocated to this worktree.
    pub slot: u32,
    /// Deterministic `VWT_PORT_OFFSET`.
    pub port_offset: u32,
    /// Path to `<worktree>/.env.vwt`.
    pub env_file: PathBuf,
    /// Source worktree hydrated from, if any.
    pub hydrated_from: Option<PathBuf>,
    /// Entries hydrated (or previewed under `--dry-run`).
    pub hydrated_entries: Vec<InitHydratedEntry>,
    /// Shared or unverifiable links not cloned.
    #[serde(default)]
    pub skipped_dir_symlinks: Vec<crate::hydrate::SkippedDirSymlink>,
    /// Byte-verified sources backdated to match the donor.
    #[serde(default)]
    pub synced_source_mtimes: usize,
    /// True when `--dry-run` prevented filesystem mutations.
    pub dry_run: bool,
}

/// Initialize and hydrate the current worktree (works inside Orca-created,
/// raw `git worktree add`, bare, and standard worktrees).
///
/// ```
/// use std::process::Command;
/// use vibe_wt::env::WtEnv;
/// use vibe_wt::ops_switch::{InitOptions, run_init};
///
/// let dir = tempfile::tempdir().unwrap();
/// assert!(Command::new("git").args(["init", "-q", "-b", "main"]).current_dir(dir.path()).status().unwrap().success());
/// assert!(Command::new("git").args(["config", "user.email", "t@example.com"]).current_dir(dir.path()).status().unwrap().success());
/// assert!(Command::new("git").args(["config", "user.name", "Tester"]).current_dir(dir.path()).status().unwrap().success());
/// assert!(Command::new("git").args(["commit", "--allow-empty", "-m", "init", "-q"]).current_dir(dir.path()).status().unwrap().success());
/// let report = run_init(dir.path(), &WtEnv::empty(), &InitOptions::default()).unwrap();
/// assert_eq!(report.slot, 0);
/// assert!(report.env_file.exists());
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn run_init(cwd: &Path, env: &WtEnv, opts: &InitOptions) -> WtResult<InitReport> {
    run_init_with_display(cwd, env, opts, crate::display::DisplayPolicy::Quiet)
}

/// Initialize with invocation-scoped hydration progress.
/// ```
/// let _init = vibe_wt::ops_switch::run_init_with_display;
/// ```
pub fn run_init_with_display(
    cwd: &Path,
    env: &WtEnv,
    opts: &InitOptions,
    display: crate::display::DisplayPolicy,
) -> WtResult<InitReport> {
    opts.run_with_force(cwd, env, display, false)
}
impl InitOptions {
    /// Initialize, replacing existing hydrated entries only when explicitly requested.
    /// ```
    /// let _run = vibe_wt::ops_switch::InitOptions::run_with_force;
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn run_with_force(
        &self,
        cwd: &Path,
        env: &WtEnv,
        display: crate::display::DisplayPolicy,
        force: bool,
    ) -> WtResult<InitReport> {
        init(cwd, env, self, display, force)
    }
    fn source(&self, target: &Path) -> WtResult<Option<PathBuf>> {
        let Some(p) = &self.from else { return Ok(None) };
        let src = canonicalize_with_parents(p);
        if !p.is_dir() || src == target {
            return Err(WtError::InvalidInput {
                field: "from".into(),
                reason: format!("invalid source directory: {}", p.display()),
            });
        }
        Ok(Some(src))
    }
}
fn init(
    cwd: &Path,
    env: &WtEnv,
    opts: &InitOptions,
    display: crate::display::DisplayPolicy,
    force: bool,
) -> WtResult<InitReport> {
    let repo = RepoContext::discover(cwd)?;
    let wt_root = repo
        .worktree_root
        .clone()
        .ok_or_else(|| WtError::InvalidInput {
            field: "cwd".to_owned(),
            reason: "cannot run `vwt init` outside a checked-out worktree".to_owned(),
        })?;
    opts.source(&canonicalize_with_parents(&wt_root))?;
    let cli_ov = CliConfigOverrides {
        default_link_mode: opts.link_mode,
        ..CliConfigOverrides::default()
    };
    let cfg = ResolvedConfig::load(&repo, Some(&wt_root), env, &cli_ov)?;
    let approved = if opts.dry_run {
        ApprovedHookPlan::empty()
    } else {
        let store = load_approvals(env)?;
        HookPlan::collect(
            &repo,
            Some(&wt_root),
            env,
            &cli_ov,
            &[HookPhase::PreInit, HookPhase::PostInit],
        )?
        .approve(&store, opts.yes, opts.is_tty)?
    };
    init_worktree_with_plan_and_force(
        &repo,
        &wt_root,
        env,
        &cfg,
        opts,
        &approved,
        display,
        &ProtectionManifest::default(),
        force,
        true,
        false,
        None,
    )
}

#[allow(dead_code)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn init_worktree_with_plan(
    repo: &RepoContext,
    wt_root: &Path,
    env: &WtEnv,
    cfg: &ResolvedConfig,
    opts: &InitOptions,
    approved: &ApprovedHookPlan,
    display: crate::display::DisplayPolicy,
    paths: &ProtectionManifest,
) -> WtResult<InitReport> {
    init_worktree_with_plan_and_force(
        repo, wt_root, env, cfg, opts, approved, display, paths, false, true, false, None,
    )
}
#[allow(clippy::too_many_arguments)]
pub(crate) fn init_worktree_without_post_init(
    repo: &RepoContext,
    wt_root: &Path,
    env: &WtEnv,
    cfg: &ResolvedConfig,
    opts: &InitOptions,
    approved: &ApprovedHookPlan,
    display: crate::display::DisplayPolicy,
    paths: &ProtectionManifest,
    is_newly_created: bool,
    dirty_copied_files: Option<&BTreeSet<PathBuf>>,
) -> WtResult<InitReport> {
    init_worktree_with_plan_and_force(
        repo,
        wt_root,
        env,
        cfg,
        opts,
        approved,
        display,
        paths,
        false,
        false,
        is_newly_created,
        dirty_copied_files,
    )
}
#[allow(clippy::too_many_arguments)]
fn init_worktree_with_plan_and_force(
    repo: &RepoContext,
    wt_root: &Path,
    env: &WtEnv,
    cfg: &ResolvedConfig,
    opts: &InitOptions,
    approved: &ApprovedHookPlan,
    display: crate::display::DisplayPolicy,
    paths: &ProtectionManifest,
    force: bool,
    run_post_init: bool,
    is_newly_created: bool,
    dirty_copied_files: Option<&BTreeSet<PathBuf>>,
) -> WtResult<InitReport> {
    let canon_wt = canonicalize_with_parents(wt_root);
    let default_branch = repo.default_branch_with_offline(env.offline)?.branch;
    let worktrees = repo.list_worktrees()?;
    let live_paths: Vec<PathBuf> = worktrees.iter().map(|w| w.path.clone()).collect();
    let branch = worktrees
        .iter()
        .find(|w| w.path == canon_wt)
        .and_then(|w| w.branch.clone())
        .or_else(|| current_branch_name(repo, &canon_wt))
        .unwrap_or_else(|| "HEAD".to_owned());
    let is_primary = is_main_worktree(repo, &canon_wt);

    let allocator = SlotAllocator::new(&repo.git_common_dir, &repo.repo_name, cfg.port_stride);
    let source_wt = choose_hydration_source(repo, &canon_wt, &worktrees, &default_branch, opts)?;

    if opts.dry_run {
        let slot = preview_slot(&allocator, &canon_wt, is_primary, &live_paths)?;
        let port_offset = slot.saturating_mul(u32::from(cfg.port_stride));
        let mut hydrated_entries = Vec::new();
        if let Some(src) = &source_wt {
            let (discovered, _) =
                discover_hydration_candidates(repo, src, &canon_wt, cfg, &live_paths, paths)?;
            for rel in discovered {
                let mode = resolve_rule_mode(&rel, &cfg.hydrate, cfg.default_link_mode);
                hydrated_entries.push(InitHydratedEntry {
                    rel_path: rel,
                    mode,
                    files: 0,
                    bytes: 0,
                });
            }
        }
        return Ok(InitReport {
            hydration: Default::default(),
            planned_resources: super::resources::preview(
                repo,
                cfg,
                &canon_wt,
                &branch,
                &default_branch,
                Some(slot),
                false,
            )?,
            worktree_path: canon_wt.clone(),
            branch,
            base_branch: default_branch,
            slot,
            port_offset,
            env_file: canon_wt.join(".env.vwt"),
            hydrated_from: source_wt,
            hydrated_entries,
            skipped_dir_symlinks: vec![],
            synced_source_mtimes: 0,
            dry_run: true,
        });
    }

    let plan = if run_post_init && !cfg.resources.is_empty() {
        Some(crate::hooks::resources::collect_approved_resources(
            repo,
            &cfg.resources,
            &load_approvals(env)?,
            opts.yes,
            opts.is_tty,
            true,
            false,
        )?)
    } else {
        None
    };
    register_repo_in_env(repo, env)?;
    let record = allocator.allocate(&canon_wt, &branch, is_primary, &live_paths)?;
    let env_vars = allocator.env_vars_for(&record, &default_branch);

    let hook_ctx = HookContext {
        repo: repo.repo_name.clone(),
        repo_root: repo.repo_root.clone(),
        worktree_path: canon_wt.clone(),
        branch: branch.clone(),
        target_branch: Some(default_branch.clone()),
        slot: Some(record.slot),
        port_offset: Some(env_vars.vwt_port_offset),
    };
    approved.run_phase(HookPhase::PreInit, &hook_ctx)?;

    let env_file = allocator.write_env_file(&canon_wt, &env_vars)?;
    let _ = ensure_env_vwt_excluded(&repo.git_common_dir);
    let mut hydrated_entries = Vec::new();
    let mut hydration = HydrationStats::default();
    let mut skipped_dir_symlinks = Vec::new();
    let mut synced_source_mtimes = 0;
    if let Some(src) = &source_wt {
        let cache = CapabilityCache::new();
        let report = hydrate_protected_with_force(
            repo,
            src,
            &canon_wt,
            cfg,
            &live_paths,
            &cache,
            display,
            paths,
            force,
        )?;
        hydration = HydrationStats::from_report(&report, src, &canon_wt);
        crate::hydrate::report_fallback(repo, &canon_wt, env, &report, display);
        skipped_dir_symlinks = report.skipped_dir_symlinks;
        synced_source_mtimes = crate::hydrate::sync_donor_source_mtimes(
            repo,
            src,
            &canon_wt,
            cfg.sync_source_mtime,
            is_newly_created,
            dirty_copied_files,
        )?;
        use crate::display::DisplayPolicy;
        if synced_source_mtimes > 0
            && !matches!(display, DisplayPolicy::Quiet | DisplayPolicy::Json)
        {
            eprintln!(
                "Preserved build timestamps on {synced_source_mtimes} unchanged source file{} so incremental builds stay warm.",
                if synced_source_mtimes == 1 { "" } else { "s" }
            );
        }
        for entry in report.entries {
            hydrated_entries.push(InitHydratedEntry {
                rel_path: entry.rel_path,
                mode: entry.mode,
                files: entry.stats.files,
                bytes: entry.stats.bytes,
            });
        }
    }

    let mut planned_resources = vec![];
    if let Some(plan) = plan {
        let machine = matches!(
            display,
            crate::display::DisplayPolicy::Json | crate::display::DisplayPolicy::Quiet
        );
        crate::hooks::with_scheduling(None, machine, || {
            approved.run_phase(HookPhase::PostInit, &hook_ctx)
        })?;
        planned_resources = plan.run_up(&hook_ctx, machine)?;
    } else if run_post_init {
        approved.run_phase(HookPhase::PostInit, &hook_ctx)?;
    }

    if !opts.dry_run && !is_newly_created {
        crate::lifetime::ensure_manual_if_absent(&repo.git_common_dir, &canon_wt)?;
    }
    Ok(InitReport {
        hydration,
        planned_resources,
        worktree_path: canon_wt,
        branch,
        base_branch: default_branch,
        slot: record.slot,
        port_offset: env_vars.vwt_port_offset,
        env_file,
        hydrated_from: source_wt,
        hydrated_entries,
        skipped_dir_symlinks,
        synced_source_mtimes,
        dry_run: false,
    })
}

pub(crate) fn preview_slot(
    allocator: &SlotAllocator,
    wt_path: &Path,
    is_primary: bool,
    live_worktrees: &[PathBuf],
) -> WtResult<u32> {
    let live_set: BTreeSet<_> = live_worktrees
        .iter()
        .map(|p| canonicalize_with_parents(p))
        .collect();
    let canon = canonicalize_with_parents(wt_path);
    let mut existing = allocator.list_unlocked()?;
    let quarantine = allocator
        .state_path()
        .parent()
        .and_then(Path::parent)
        .map(crate::hooks::unreleased::quarantined_slots)
        .transpose()?
        .unwrap_or_default();
    existing.retain(|r| !quarantine.contains(&r.slot));
    existing.retain(|r| {
        live_set.is_empty()
            || (!wt_path.as_os_str().is_empty() && r.path == canon)
            || live_set.contains(&r.path)
    });
    if !wt_path.as_os_str().is_empty() {
        let canon = canonicalize_with_parents(wt_path);
        if let Some(rec) = existing.iter().find(|r| r.path == canon) {
            return Ok(rec.slot);
        }
    }
    if is_primary {
        return Ok(0);
    }
    let used: BTreeSet<u32> = existing.iter().map(|r| r.slot).chain(quarantine).collect();
    Ok((1u32..).find(|c| !used.contains(c)).unwrap_or(1))
}

pub(crate) fn register_repo_in_env(repo: &RepoContext, env: &WtEnv) -> WtResult<()> {
    let Some(reg_path) = env.repos_registry_path() else {
        return Ok(());
    };
    let mut reg = RepoRegistry::load(&reg_path)?;
    reg.register(RegisteredRepo {
        name: repo.repo_name.clone(),
        git_common_dir: repo.git_common_dir.clone(),
        repo_root: repo.repo_root.clone(),
    });
    reg.save(&reg_path)
}

pub(crate) fn load_approvals(env: &WtEnv) -> WtResult<ApprovalsStore> {
    match env.approvals_path() {
        Some(path) => ApprovalsStore::load(&path),
        None => Ok(ApprovalsStore::default()),
    }
}

pub(crate) fn choose_hydration_source(
    repo: &RepoContext,
    target_wt: &Path,
    worktrees: &[WorktreeInfo],
    default_branch: &str,
    opts: &InitOptions,
) -> WtResult<Option<PathBuf>> {
    if let Some(src) = opts.source(target_wt)? {
        return Ok(Some(src));
    }
    if let Some(def_wt) = worktrees
        .iter()
        .find(|w| w.branch.as_deref() == Some(default_branch) && w.path != target_wt)
    {
        return Ok(Some(def_wt.path.clone()));
    }
    if !repo.is_bare && repo.repo_root != target_wt && repo.repo_root.is_dir() {
        return Ok(Some(repo.repo_root.clone()));
    }
    Ok(worktrees
        .iter()
        .find(|w| w.path != target_wt && w.path.is_dir())
        .map(|w| w.path.clone()))
}

fn current_branch_name(repo: &RepoContext, wt_path: &Path) -> Option<String> {
    let out = repo
        .git(wt_path, &["symbolic-ref", "--short", "HEAD"])
        .ok()?;
    if out.success {
        let name = out.stdout_trimmed();
        if !name.is_empty() {
            return Some(name);
        }
    }
    None
}

fn ensure_env_vwt_excluded(git_common_dir: &Path) -> WtResult<()> {
    let info_dir = git_common_dir.join("info");
    std::fs::create_dir_all(&info_dir).map_err(|err| WtError::io(&info_dir, err))?;
    let exclude_path = info_dir.join("exclude");
    let existing = match std::fs::read_to_string(&exclude_path) {
        Ok(s) => s,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(err) => return Err(WtError::io(&exclude_path, err)),
    };
    if existing.lines().any(|line| line.trim() == ".env.vwt") {
        return Ok(());
    }
    let mut updated = existing;
    if !updated.is_empty() && !updated.ends_with('\n') {
        updated.push('\n');
    }
    updated.push_str(".env.vwt\n");
    std::fs::write(&exclude_path, updated).map_err(|err| WtError::io(&exclude_path, err))
}

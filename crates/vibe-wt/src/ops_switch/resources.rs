#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::{
    display::DisplayPolicy,
    hooks::{ApprovedHookPlan, resources::*},
};
/// Explicit resource teardown and recreation receipt.
/// ```
/// use vibe_wt::ResourcesRecreateReport;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ResourcesRecreateReport {
    pub worktree_path: PathBuf,
    pub branch: String,
    pub slot: Option<u32>,
    pub planned_down: Vec<PlannedResourceCommand>,
    pub planned_up: Vec<PlannedResourceCommand>,
    pub unreleased_count: usize,
    pub dry_run: bool,
}
/// Recreate resources explicitly, approving both phases before teardown.
/// ```
/// let _ = vibe_wt::run_resources_recreate;
/// ```
pub fn run_resources_recreate(
    cwd: &Path,
    env: &WtEnv,
    target: Option<&str>,
    dry: bool,
    yes: bool,
    tty: bool,
    machine: bool,
) -> WtResult<ResourcesRecreateReport> {
    let (repo, path, branch, cfg, slot) = crate::git::audit::without_preview_writes(|| {
        let r = RepoContext::discover(cwd)?;
        let wt = crate::resolve_worktree_selector(&r, cwd, target)?;
        let path = canonicalize_with_parents(&wt.path);
        let cfg = ResolvedConfig::load(&r, Some(&path), env, &CliConfigOverrides::default())?;
        let slots = crate::SlotAllocator::new(&r.git_common_dir, &r.repo_name, cfg.port_stride)
            .list_unlocked()?
            .into_iter()
            .map(|s| (s.path, s.slot))
            .collect();
        let slot = crate::resolve_effective_port_slot(&r, &slots, &path);
        Ok((
            r,
            path,
            wt.branch.unwrap_or_else(|| "HEAD".into()),
            cfg,
            slot,
        ))
    })?;
    let run = || {
        let _lease = if dry {
            crate::lease::ensure_unleased_or_owned_readonly(
                &repo.git_common_dir,
                &path,
                env,
                "wait for the active agent to finish",
            )?;
            None
        } else {
            Some(crate::lease::acquire_owner_serialized_lease_guard(
                &repo.git_common_dir,
                &path,
                env,
                crate::lease::OWNER_SYNC_WAIT,
                "wait for the active agent to finish",
            )?)
        };
        let default = repo.default_branch_with_offline(true)?.branch;
        let ctx = context(&repo, &cfg, &path, &branch, &default, slot);
        let key = repo.git_common_dir.to_string_lossy();
        let (down, up, count) = if dry {
            (
                preview_resources(&cfg.resources, &ctx, Some(&key), true)?,
                preview_resources(&cfg.resources, &ctx, Some(&key), false)?,
                0,
            )
        } else {
            let approved = collect_approved_resources(
                &repo,
                &cfg.resources,
                &load_approvals(env)?,
                yes,
                tty,
                true,
                true,
            )?;
            let down = approved.run_down_recording_failures(&repo.git_common_dir, &ctx, machine)?;
            (
                down.released,
                approved.run_up(&ctx, machine)?,
                down.unreleased.len(),
            )
        };
        Ok(ResourcesRecreateReport {
            worktree_path: path.clone(),
            branch: branch.clone(),
            slot,
            planned_down: down,
            planned_up: up,
            unreleased_count: count,
            dry_run: dry,
        })
    };
    if dry {
        crate::git::audit::without_preview_writes(run)
    } else {
        run()
    }
}
pub(crate) fn preview_child_protection(
    repo: &RepoContext,
    opts: &SwitchOptions,
) -> WtResult<ProtectionManifest> {
    let Some(parent) = child::validate(repo, opts)? else {
        return Ok(ProtectionManifest::default());
    };
    let doc = crate::family::overlay_live_inventory(&crate::family::FamilyStore::new(
        &repo.git_common_dir,
    ))?;
    if !doc
        .nodes
        .values()
        .any(|n| Path::new(&n.path) == parent.path && n.branch.as_ref() == Some(&parent.branch))
    {
        return Err(WtError::InvalidInput {
            field: "child".into(),
            reason: "parent is not a live attached family node".into(),
        });
    }
    if opts.no_stash {
        return crate::family::transfer::base_manifest(&parent.path, &parent.oid);
    }
    if crate::git::worktree_has_active_clean_filter(&parent.path)? {
        return Err(WtError::InvalidInput { field: "child".into(), reason: "parent worktree contains files governed by external git clean/process filters; switch --child --dry-run refuses to execute external filters (pass --no-stash to preview committed files only)".into() });
    }
    crate::family::transfer::capture_readonly_manifest(
        &repo.git_common_dir,
        &parent.path,
        &parent.oid,
    )
}

pub(crate) fn validate_until(opts: &SwitchOptions) -> WtResult<()> {
    if let Some(s) = &opts.until {
        crate::lifetime::LifetimePolicy::parse(s)?;
    }
    Ok(())
}
pub(crate) fn reject_existing(opts: &SwitchOptions) -> WtResult<()> {
    if opts.until.is_some() {
        return Err(WtError::InvalidInput {
            field: "until".into(),
            reason: "already open; use vwt status --until instead".into(),
        });
    }
    Ok(())
}
pub(super) struct Plan {
    pub(super) oid: String,
    cfg: ResolvedConfig,
    approved: ApprovedResourcePlan,
}
fn destination(
    repo: &RepoContext,
    env: &WtEnv,
    opts: &SwitchOptions,
    name: &str,
    create: bool,
    parent: Option<&child::Parent>,
    review: bool,
) -> WtResult<(String, ResolvedConfig)> {
    let (oid, overlay) = if let Some(p) = parent {
        (p.oid.clone(), (!opts.no_stash).then_some(p.path.as_path()))
    } else {
        let base = if create || review {
            if !review && let Some(base) = &opts.base {
                validate_branch_name(base)?;
            }
            opts.base.clone().unwrap_or_else(|| "HEAD".into())
        } else {
            format!("refs/heads/{name}")
        };
        (
            repo.git_checked(
                &repo.git_common_dir,
                &[
                    "rev-parse",
                    "--verify",
                    "--end-of-options",
                    &format!("{base}^{{commit}}"),
                ],
            )?,
            None,
        )
    };
    let cfg = ResolvedConfig::load_for_planned_destination(
        repo,
        &oid,
        overlay,
        env,
        &CliConfigOverrides {
            default_link_mode: opts.link_mode,
            ..Default::default()
        },
    )?;
    Ok((oid, cfg))
}
pub(crate) fn preview_destination(
    repo: &RepoContext,
    env: &WtEnv,
    opts: &SwitchOptions,
    name: &str,
    create: bool,
) -> WtResult<ResolvedConfig> {
    Ok(destination(
        repo,
        env,
        opts,
        name,
        create,
        child::validate(repo, opts)?.as_ref(),
        false,
    )?
    .1)
}
pub(crate) fn preview(
    repo: &RepoContext,
    cfg: &ResolvedConfig,
    path: &Path,
    branch: &str,
    default: &str,
    slot: Option<u32>,
    down: bool,
) -> WtResult<Vec<PlannedResourceCommand>> {
    let ctx = context(repo, cfg, path, branch, default, slot);
    preview_resources(
        &cfg.resources,
        &ctx,
        Some(&repo.git_common_dir.to_string_lossy()),
        down,
    )
}
pub(crate) fn context(
    repo: &RepoContext,
    cfg: &ResolvedConfig,
    path: &Path,
    branch: &str,
    default: &str,
    slot: Option<u32>,
) -> HookContext {
    HookContext {
        repo: repo.repo_name.clone(),
        repo_root: repo.repo_root.clone(),
        worktree_path: path.into(),
        branch: branch.into(),
        target_branch: Some(default.into()),
        slot,
        port_offset: slot.map(|s| s.saturating_mul(cfg.port_stride.into())),
    }
}
pub(super) fn prepare(
    repo: &RepoContext,
    cwd: &Path,
    env: &WtEnv,
    opts: &SwitchOptions,
    cfg: &ResolvedConfig,
    wts: &[WorktreeInfo],
    default: &str,
    raw: &str,
    parent: Option<&child::Parent>,
    review: bool,
) -> WtResult<Option<Plan>> {
    let create = opts.create || opts.require_new_branch || opts.child;
    if raw == "-" {
        let prev =
            super::read_previous_worktree(&repo.git_common_dir, repo.worktree_root.as_deref())?;
        ResolvedConfig::load(repo, Some(&prev), env, &Default::default())?;
    }
    if matches!(raw, "@" | "-") {
        reject_existing(opts)?;
        return Ok(None);
    }
    let (name, hit) = crate::selector::switch_target(repo, cwd, wts, raw, default, create)?;
    if let Some(tree) = hit {
        ResolvedConfig::load(repo, Some(&tree.path), env, &Default::default())?;
        reject_existing(opts)?;
        return Ok(None);
    }

    let fresh = create && !branch_exists(repo, &name)?;
    if !create && !branch_exists(repo, &name)? {
        return Err(WtError::WorktreeNotFound { query: name });
    }
    let path = compute_destination_path(repo, cwd, cfg, &name, opts)?;
    let (oid, cfg) = destination(repo, env, opts, &name, fresh, parent, review)?;
    if opts.no_init {
        return Ok(None);
    }
    let alloc =
        crate::slots::SlotAllocator::new(&repo.git_common_dir, &repo.repo_name, cfg.port_stride);
    let paths = wts.iter().map(|w| w.path.clone()).collect::<Vec<_>>();
    let slot = init::preview_slot(&alloc, &path, false, &paths)?;
    let approved = collect_approved_resources(
        repo,
        &cfg.resources,
        &load_approvals(env)?,
        opts.yes,
        opts.is_tty,
        true,
        false,
    )?;
    preview(repo, &cfg, &path, &name, default, Some(slot), false)?;
    Ok(Some(Plan { oid, cfg, approved }))
}
pub(super) fn check(cfg: &ResolvedConfig, plan: Option<&Plan>) -> WtResult<()> {
    if plan.is_some_and(|p| p.cfg.recipe_snapshot != cfg.recipe_snapshot) {
        return Err(crate::recipe::invalid(
            "destination recipe changed during checkout",
        ));
    }
    if plan.is_none_or(|p| p.cfg.resources != cfg.resources) {
        return Err(WtError::InvalidInput {
            field: "resources".into(),
            reason: "destination resources changed during checkout".into(),
        });
    }
    Ok(())
}
pub(super) fn finish(
    repo: &RepoContext,
    hooks: &ApprovedHookPlan,
    ctx: &HookContext,
    plan: Option<&Plan>,
    cfg: &ResolvedConfig,
    display: DisplayPolicy,
    wait: bool,
) -> WtResult<()> {
    let finish = || {
        if let Some(plan) = plan {
            if cfg.resources.is_empty() {
                hooks.run_phases(&[HookPhase::PostInit, HookPhase::PostSwitch], ctx)?;
                return Ok(());
            }
            preview_resources(
                &cfg.resources,
                ctx,
                Some(&repo.git_common_dir.to_string_lossy()),
                false,
            )?;
            let machine = matches!(display, DisplayPolicy::Json | DisplayPolicy::Quiet);
            crate::hooks::with_scheduling(None, machine, || {
                hooks.run_phase(HookPhase::PostInit, ctx)
            })?;
            plan.approved.run_up(ctx, machine)?;
        }
        hooks.run_phase(HookPhase::PostSwitch, ctx)?;
        Ok(())
    };
    if wait {
        crate::hooks::with_scheduling(
            None,
            matches!(display, DisplayPolicy::Json | DisplayPolicy::Quiet),
            finish,
        )
    } else {
        finish()
    }
}

pub(crate) fn maybe_auto_prune_after_cli_command(
    cwd: &Path,
    env: &WtEnv,
    policy: DisplayPolicy,
    target: Option<&Path>,
    branches: &[&str],
) {
    use std::cell::Cell;
    thread_local! {static ACTIVE:Cell<bool>=const{Cell::new(false)};}
    if policy == DisplayPolicy::Quiet || ACTIVE.replace(true) {
        return;
    }
    let result = (|| -> WtResult<()> {
        if !crate::config::load_user_prefs(env)?.lifetime_auto_prune {
            return Ok(());
        }
        let root = if cwd.is_dir() {
            cwd
        } else if let Some(t) = target {
            t
        } else {
            return Ok(());
        };
        let repo = RepoContext::discover(root)?;
        let mut paths = vec![canonicalize_with_parents(cwd)];
        paths.extend(repo.worktree_root.clone());
        paths.extend(target.map(canonicalize_with_parents));
        for w in repo.list_worktrees()? {
            if w.branch.as_deref().is_some_and(|b| branches.contains(&b)) {
                paths.push(w.path)
            }
        }
        crate::ops_remove::prune_lifecycle::auto(root, env, &paths)
    })();
    ACTIVE.set(false);
    if let Err(e) = result {
        eprintln!("Automatic prune: {e}")
    }
}
pub(crate) fn read_checked_blob_at_commit(
    repo: &RepoContext,
    oid: &str,
    rel: &str,
) -> WtResult<Option<String>> {
    use crate::family::transfer::git;
    let root = &repo.git_common_dir;
    let c = root.to_string_lossy();
    let out = git(
        root,
        None,
        &[
            "--git-dir",
            &c,
            "ls-tree",
            "-z",
            "--full-tree",
            "--",
            oid,
            rel,
        ],
    )?;
    if out.is_empty() {
        return Ok(None);
    }
    let bad = || WtError::ConfigParse {
        path: rel.into(),
        message: "expected a regular UTF-8 blob".into(),
    };
    let (meta, name) = std::str::from_utf8(&out)
        .ok()
        .and_then(|s| s.strip_suffix('\0'))
        .and_then(|s| s.split_once('\t'))
        .ok_or_else(bad)?;
    let fields = meta.split_whitespace().collect::<Vec<_>>();
    let ["100644" | "100755", "blob", blob] = fields.as_slice() else {
        return Err(bad());
    };
    if name != rel {
        return Err(bad());
    }
    if repo
        .git_checked(root, &["cat-file", "-s", blob])?
        .trim()
        .parse::<usize>()
        .map_err(|_| bad())?
        > crate::recipe::LIMIT
    {
        return Err(bad());
    }
    String::from_utf8(git(
        root,
        None,
        &["--git-dir", &c, "cat-file", "blob", blob],
    )?)
    .map(Some)
    .map_err(|_| bad())
}

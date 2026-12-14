//! Resource plans retain only the phases approved for this invocation.
#![deny(unsafe_code)]
use super::{
    HookContext,
    unreleased::{self, UnreleasedResourceRecord},
};
use crate::{
    config::{ApprovalsStore, CliConfigOverrides, ResolvedConfig, ResourceSpec},
    env::WtEnv,
    error::{WtError, WtResult},
    git::RepoContext,
    slots::SlotAllocator,
};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
};
const UP: &str = "resource-up";
const DOWN: &str = "resource-down";
const CHECK: &str = "resource-check";
fn resource_vars(
    ctx: &HookContext,
    phase_label: &str,
    resource_name: &str,
    common: Option<&str>,
) -> Value {
    let root = ctx.repo_root.to_string_lossy();
    let wt = ctx.worktree_path.to_string_lossy();
    let mut vars = json!({"branch":ctx.branch,"repo":ctx.repo,"repo_path":root,"repo_root":root,"worktree":wt,"worktree_path":wt,"cwd":wt,"hook_type":phase_label,"resource_name":resource_name,"vars":{}});
    for (key, val) in [
        ("slot", json!(ctx.slot)),
        ("port_offset", json!(ctx.port_offset)),
        ("target", json!(ctx.target_branch)),
        ("git_common_dir", json!(common)),
        (
            "worktree_name",
            json!(ctx.worktree_path.file_name().map(|n| n.to_string_lossy())),
        ),
    ] {
        if !val.is_null() {
            vars[key] = val;
        }
    }
    vars
}
fn render(
    ctx: &HookContext,
    common: Option<&str>,
    name: &str,
    phase: &str,
    raw: &str,
) -> WtResult<String> {
    let vars = resource_vars(ctx, phase, name, common);
    crate::template::eval_template(
        raw,
        crate::cli::EvalContext::Hook,
        &vars,
        "approved resources",
        phase,
    )
}
fn command(ctx: &HookContext, name: &str, phase: &str, rendered: &str) -> Command {
    let (shell, flag) = if cfg!(windows) {
        ("cmd", "/C")
    } else {
        ("sh", "-c")
    };
    let mut cmd = Command::new(shell);
    cmd.args([flag, rendered])
        .current_dir(if ctx.worktree_path.is_dir() {
            &ctx.worktree_path
        } else {
            &ctx.repo_root
        });
    for key in crate::git::INHERITED_GIT_PATH_VARS {
        cmd.env_remove(key);
    }
    for key in [
        "VWT_HOOK_PHASE",
        "VWT_RESOURCE_NAME",
        "VWT_REPO",
        "VWT_REPO_ROOT",
        "VWT_WORKTREE",
        "VWT_BRANCH",
        "VWT_TARGET_BRANCH",
        "VWT_SLOT",
        "VWT_PORT_OFFSET",
    ] {
        cmd.env_remove(key);
    }
    cmd.env("VWT_HOOK_PHASE", phase)
        .env("VWT_RESOURCE_NAME", name)
        .env("VWT_REPO", &ctx.repo)
        .env("VWT_REPO_ROOT", &ctx.repo_root)
        .env("VWT_WORKTREE", &ctx.worktree_path)
        .env("VWT_BRANCH", &ctx.branch);
    if let Some(t) = &ctx.target_branch {
        cmd.env("VWT_TARGET_BRANCH", t);
    }
    if let Some(s) = ctx.slot {
        cmd.env("VWT_SLOT", s.to_string());
    }
    if let Some(p) = ctx.port_offset {
        cmd.env("VWT_PORT_OFFSET", p.to_string());
    }
    cmd
}
fn execute(
    ctx: &HookContext,
    name: &str,
    phase: &str,
    rendered: &str,
    machine: bool,
) -> WtResult<()> {
    let mut cmd = command(ctx, name, phase, rendered);
    if machine {
        cmd.stdout(io::stderr());
    }
    let status = cmd
        .status()
        .map_err(|e| WtError::io(&ctx.worktree_path, e))?;
    if !status.success() {
        return Err(WtError::HookFailed {
            phase: format!("{phase}:{name}"),
            command: rendered.into(),
            code: status.code(),
        });
    }
    Ok(())
}
/// A rendered command, not itself permission to execute.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
/// ```
/// let _: Option<vibe_wt::hooks::resources::PlannedResourceCommand> = None;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct PlannedResourceCommand {
    pub name: String,
    pub phase: String,
    pub rendered: String,
}
fn planned(
    spec: &ResourceSpec,
    ctx: &HookContext,
    common: Option<&str>,
    down: bool,
) -> WtResult<PlannedResourceCommand> {
    let (phase, raw) = if down {
        (DOWN, &spec.down)
    } else {
        (UP, &spec.up)
    };
    Ok(PlannedResourceCommand {
        name: spec.name.clone(),
        phase: phase.into(),
        rendered: render(ctx, common, &spec.name, phase, raw)?,
    })
}
/// Preview in execution order without prompting or spawning.
/// ```
/// let _ = vibe_wt::hooks::resources::preview_resources;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn preview_resources(
    specs: &[ResourceSpec],
    ctx: &HookContext,
    common: Option<&str>,
    is_down: bool,
) -> WtResult<Vec<PlannedResourceCommand>> {
    let iter = specs.iter().map(|s| planned(s, ctx, common, is_down));
    if is_down {
        iter.rev().collect()
    } else {
        iter.collect()
    }
}
/// An immutable snapshot of consent for particular phases.
#[derive(Debug)]
/// ```
/// let _: Option<vibe_wt::hooks::resources::ApprovedResourcePlan> = None;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct ApprovedResourcePlan {
    repo_key: String,
    pub(crate) specs: Vec<ResourceSpec>,
    allow_up: bool,
    allow_down: bool,
}
fn consent(key: &str, phase: &str, raw: &str, yes: bool, tty: bool) -> WtResult<()> {
    if yes {
        return Ok(());
    }
    if tty {
        let label = if phase == "resource-down-recovered" {
            "recovered resource-down"
        } else {
            phase
        };
        eprint!(
            "Execute {label} command `{}`? [y/N] ",
            crate::display::safe_text(raw)
        );
        let mut line = String::new();
        if io::stderr().flush().is_ok()
            && io::stdin().read_line(&mut line).is_ok()
            && matches!(line.trim().to_ascii_lowercase().as_str(), "y" | "yes")
        {
            return Ok(());
        }
    }
    Err(WtError::HookApprovalRequired {
        repo_key: key.into(),
        phase: phase.into(),
        commands: vec![raw.into()],
    })
}
/// Check exact template keys or obtain one-shot consent, never modifying the store.
/// ```
/// let _ = vibe_wt::hooks::resources::collect_approved_resources;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn collect_approved_resources(
    repo: &RepoContext,
    specs: &[ResourceSpec],
    store: &ApprovalsStore,
    yes: bool,
    is_tty: bool,
    need_up: bool,
    need_down: bool,
) -> WtResult<ApprovedResourcePlan> {
    let repo_key = repo.git_common_dir.to_string_lossy().into_owned();
    for s in specs {
        for (needed, phase, raw) in [(need_up, UP, &s.up), (need_down, DOWN, &s.down)] {
            if needed && !store.is_approved(&repo_key, raw) {
                consent(&repo_key, phase, raw, yes, is_tty)?;
            }
        }
    }
    Ok(ApprovedResourcePlan {
        repo_key,
        specs: specs.to_vec(),
        allow_up: need_up,
        allow_down: need_down,
    })
}
/// Failed releases are durable and do not abort the remaining teardown.
#[derive(Debug, Default, Serialize)]
/// ```
/// let _: Option<vibe_wt::hooks::resources::ResourceDownOutcome> = None;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct ResourceDownOutcome {
    pub released: Vec<PlannedResourceCommand>,
    pub unreleased: Vec<UnreleasedResourceRecord>,
}
fn denied(phase: &str) -> WtError {
    WtError::InvalidInput {
        field: "resources".into(),
        reason: format!("{phase} phase was not approved in this plan"),
    }
}
impl ApprovedResourcePlan {
    /// Start in declaration order, stopping at the first failure.
    /// ```
    /// let _ = vibe_wt::hooks::resources::ApprovedResourcePlan::run_up;
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
    )]
    pub fn run_up(
        &self,
        ctx: &HookContext,
        machine_output: bool,
    ) -> WtResult<Vec<PlannedResourceCommand>> {
        if !self.allow_up {
            return Err(denied(UP));
        }
        self.specs
            .iter()
            .map(|s| {
                let p = planned(s, ctx, Some(&self.repo_key), false)?;
                execute(ctx, &p.name, UP, &p.rendered, machine_output)?;
                Ok(p)
            })
            .collect()
    }
    /// Release in reverse order, quarantining each failure before continuing.
    /// ```
    /// let _ = vibe_wt::hooks::resources::ApprovedResourcePlan::run_down_recording_failures;
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
    )]
    pub fn run_down_recording_failures(
        &self,
        git_common_dir: &Path,
        ctx: &HookContext,
        machine_output: bool,
    ) -> WtResult<ResourceDownOutcome> {
        if !self.allow_down {
            return Err(denied(DOWN));
        }
        let mut outcome = ResourceDownOutcome::default();
        for s in self.specs.iter().rev() {
            let (rendered, error) = match planned(s, ctx, Some(&self.repo_key), true) {
                Err(e) => (None, e),
                Ok(p) => match execute(ctx, &p.name, DOWN, &p.rendered, machine_output) {
                    Ok(()) => {
                        outcome.released.push(p);
                        continue;
                    }
                    Err(e) => (Some(p.rendered), e),
                },
            };
            let record = unreleased::failure(ctx, s, rendered, error);
            outcome
                .unreleased
                .push(unreleased::record_unreleased(git_common_dir, record)?);
        }
        Ok(outcome)
    }
}
/// Only approved checks can establish health.
#[derive(Debug, PartialEq, Eq, Serialize)]
/// ```
/// let _: Option<vibe_wt::hooks::resources::ResourceHealthState> = None;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub enum ResourceHealthState {
    Up,
    Down {
        exit_code: Option<i32>,
        detail: Option<String>,
    },
    Unchecked,
    Unapproved,
    RenderError {
        detail: String,
    },
}
/// Render diagnostics are independent of check health.
#[derive(Debug, Serialize)]
/// ```
/// let _: Option<vibe_wt::hooks::resources::DeclaredResourceStatus> = None;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct DeclaredResourceStatus {
    pub name: String,
    pub rendered_up: Option<String>,
    pub rendered_down: Option<String>,
    pub rendered_check: Option<String>,
    pub render_error: Option<String>,
    pub state: ResourceHealthState,
}
/// Worktree declarations alongside repository-wide failed releases.
#[derive(Debug, Serialize)]
/// ```
/// let _: Option<vibe_wt::hooks::resources::ResourcesStatusReport> = None;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct ResourcesStatusReport {
    pub worktree_path: PathBuf,
    pub branch: String,
    pub slot: Option<u32>,
    pub declared: Vec<DeclaredResourceStatus>,
    pub unreleased: Vec<UnreleasedResourceRecord>,
}
fn approvals(env: &WtEnv) -> WtResult<ApprovalsStore> {
    match env.approvals_path() {
        Some(p) => ApprovalsStore::load(&p),
        None => Ok(ApprovalsStore::default()),
    }
}
fn health(
    ctx: &HookContext,
    key: &str,
    store: &ApprovalsStore,
    s: &ResourceSpec,
) -> DeclaredResourceStatus {
    use ResourceHealthState::*;
    let eval = |phase, raw: &str| render(ctx, Some(key), &s.name, phase, raw);
    let up = eval(UP, &s.up);
    let down = eval(DOWN, &s.down);
    let clean_err = |e: &WtError| crate::display::strip_spec_uris(&e.to_string());
    let mut render_error = up.as_ref().err().or(down.as_ref().err()).map(clean_err);
    let mut rendered_check = None;
    let state = match s.check.as_deref() {
        None => Unchecked,
        Some(raw) if !store.is_approved(key, raw) => Unapproved,
        Some(raw) => match eval(CHECK, raw) {
            Err(e) => {
                let detail = clean_err(&e);
                render_error.get_or_insert_with(|| detail.clone());
                RenderError { detail }
            }
            Ok(cmd) => {
                let result = command(ctx, &s.name, CHECK, &cmd).output();
                rendered_check = Some(cmd);
                match result {
                    Ok(out) if out.status.success() => Up,
                    Ok(out) => Down {
                        exit_code: out.status.code(),
                        detail: None,
                    },
                    Err(e) => Down {
                        exit_code: None,
                        detail: Some(e.to_string()),
                    },
                }
            }
        },
    };
    DeclaredResourceStatus {
        name: s.name.clone(),
        rendered_up: up.ok(),
        rendered_down: down.ok(),
        rendered_check,
        render_error,
        state,
    }
}
/// Suppress writes during discovery, then run only explicitly approved checks.
/// ```
/// let _ = vibe_wt::hooks::resources::run_resources_status;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn run_resources_status(
    cwd: &Path,
    env: &WtEnv,
    target: Option<&str>,
) -> WtResult<ResourcesStatusReport> {
    let (ctx, key, specs, store, unreleased) = crate::git::audit::without_preview_writes(|| {
        let repo = RepoContext::discover(cwd)?;
        let wt = crate::resolve_worktree_selector(&repo, cwd, target)?;
        let canon_wt = crate::git::canonicalize_with_parents(&wt.path);
        let default_branch = repo.default_branch_with_offline(true)?.branch;
        let cfg =
            ResolvedConfig::load(&repo, Some(&canon_wt), env, &CliConfigOverrides::default())?;
        let slot_map: std::collections::BTreeMap<PathBuf, u32> =
            SlotAllocator::new(&repo.git_common_dir, &repo.repo_name, cfg.port_stride)
                .list_unlocked()?
                .into_iter()
                .map(|r| (crate::git::canonicalize_with_parents(&r.path), r.slot))
                .collect();
        let slot = crate::resolve_effective_port_slot(&repo, &slot_map, &canon_wt);
        let key = repo.git_common_dir.to_string_lossy().into_owned();
        let ctx = HookContext {
            repo: repo.repo_name,
            repo_root: repo.repo_root,
            worktree_path: canon_wt,
            branch: wt.branch.unwrap_or_else(|| "HEAD".into()),
            target_branch: Some(default_branch),
            slot,
            port_offset: slot.map(|s| s.saturating_mul(u32::from(cfg.port_stride))),
        };
        Ok((
            ctx,
            key,
            cfg.resources,
            approvals(env)?,
            unreleased::list_unreleased_readonly(&repo.git_common_dir)?,
        ))
    })?;
    let declared = specs
        .iter()
        .map(|s| health(&ctx, &key, &store, s))
        .collect();
    Ok(ResourcesStatusReport {
        worktree_path: ctx.worktree_path,
        branch: ctx.branch,
        slot: ctx.slot,
        declared,
        unreleased,
    })
}
/// Re-render and re-authorize before retrying; clear only the same revision.
/// ```
/// let _ = vibe_wt::hooks::resources::run_resources_down_retry;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn run_resources_down_retry(
    cwd: &Path,
    env: &WtEnv,
    selector: &str,
    yes: bool,
    is_tty: bool,
    machine_output: bool,
) -> WtResult<UnreleasedResourceRecord> {
    let repo = RepoContext::discover(cwd)?;
    let key = repo.git_common_dir.to_string_lossy();
    let entry = unreleased::resolve_unreleased_selector(&repo.git_common_dir, selector)?;
    if !approvals(env)?.is_approved(&key, &entry.raw_down_template) {
        consent(&key, DOWN, &entry.raw_down_template, yes, is_tty)?;
    }
    let ctx = HookContext {
        repo: entry.repo_name.clone(),
        repo_root: entry.repo_root.clone(),
        worktree_path: entry.worktree_path.clone(),
        branch: entry.branch.clone(),
        target_branch: entry.target_branch.clone(),
        slot: entry.slot,
        port_offset: entry.port_offset,
    };
    let rerendered = render(
        &ctx,
        Some(&key),
        &entry.name,
        DOWN,
        &entry.raw_down_template,
    )?;
    if let Some(expected) = &entry.rendered_down {
        if &rerendered != expected {
            return Err(WtError::SafetyGate{gate:"resource-tamper".into(),path:entry.worktree_path.clone(),reason:"persisted rendered resource command does not match approved raw template and bound slot context".into()});
        }
    } else {
        consent(&key, "resource-down-recovered", &rerendered, yes, is_tty)?;
    }
    execute(&ctx, &entry.name, DOWN, &rerendered, machine_output)?;
    if !unreleased::remove_unreleased_matching(&repo.git_common_dir, &entry)? {
        return Err(WtError::InvalidInput {
            field: "resource".into(),
            reason: "unreleased resource record changed concurrently; retry `vwt resources status`"
                .into(),
        });
    }
    Ok(entry)
}

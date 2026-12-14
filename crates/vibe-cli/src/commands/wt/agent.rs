//! Resolve a registered worktree without mutating it or the caller’s cwd.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-AGENT");
use crate::{
    commands::agent::launch::{self, LaunchDisposition, Request},
    output::Context,
};
use anyhow::{Context as _, Result, ensure};
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};
use vibe_wt::{WtEnv, parse_worktree_porcelain_z, run_git};
pub(crate) fn target_dir(cwd: &Path, selector: Option<&str>) -> Result<PathBuf> {
    if let Some(selector) = selector {
        let list = run_git(cwd, &["worktree", "list", "--porcelain", "-z"], &[], None)?;
        let path = cwd
            .join(selector)
            .canonicalize()
            .ok()
            .map(|p| vibe_wt::strip_verbatim_prefix(&p));
        ensure!(
            list.success,
            "cannot list worktrees: {}",
            String::from_utf8_lossy(&list.stderr)
        );
        let mut matches = parse_worktree_porcelain_z(&list.stdout)
            .into_iter()
            .filter(|w| {
                !w.is_bare
                    && !w.is_prunable
                    && (w.branch.as_deref() == Some(selector) || path.as_ref() == Some(&w.path))
            });
        let selected = matches.next().with_context(|| {
            format!("no registered worktree `{selector}`; run `git worktree list`")
        })?;
        ensure!(
            matches.next().is_none(),
            "ambiguous worktree `{selector}`; pass its absolute path"
        );
        return Ok(selected.path.canonicalize()?);
    }
    let top = run_git(cwd, &["rev-parse", "--show-toplevel"], &[], None)?;
    ensure!(
        top.success,
        "select a Git worktree or use --worktree <branch|path>"
    );
    let line = std::str::from_utf8(&top.stdout)?
        .strip_suffix('\n')
        .context("invalid Git worktree path")?;
    #[cfg(windows)]
    let line = line.strip_suffix('\r').unwrap_or(line);
    Ok(Path::new(line).canonicalize()?)
}

pub(crate) fn run(
    ctx: &Context,
    cwd: &Path,
    env: &WtEnv,
    yes: bool,
    offline: bool,
    args: Vec<OsString>,
) -> Result<i32> {
    let words = args
        .into_iter()
        .map(|arg| {
            arg.into_string()
                .ok()
                .context("launcher arguments must be UTF-8")
        })
        .collect::<Result<Vec<_>>>()?;
    let mut env = env.clone();
    env.offline |= offline;
    launch_request(ctx, cwd, &env, yes, Request::parse(words, true)?)
}
pub(crate) fn run_picker(ctx: &Context, path: &Path, env: &WtEnv, offline: bool) -> Result<i32> {
    run(
        ctx,
        path,
        env,
        false,
        offline,
        vec!["--pick-launcher".into(), "--worktree".into(), path.into()],
    )
    .map_err(super::sanitize_wt_anyhow)
}
use launch::{
    worktree_exit::{self, WorktreeLease},
    worktree_mods::{WorktreeExitStrategy as Strategy, WorktreeMods, WorktreeTarget as Target},
};
use std::io::{self, IsTerminal};
use vibe_wt::{
    RepoContext, WtError,
    ops_switch::{SwitchOptions, SwitchReport, run_switch},
};

use crate::commands::{tree::tui::settings::ui_prefs::UiLaunchMode, workspace_tui::ShellMode};
fn selector_backend(explicit: Option<UiLaunchMode>, resolved: UiLaunchMode) -> Option<ShellMode> {
    match explicit.unwrap_or(resolved) {
        UiLaunchMode::Simple => None,
        UiLaunchMode::Full if explicit.is_some() => Some(ShellMode::Full),
        _ => Some(ShellMode::Zen),
    }
}

#[test]
fn wtw5_backend_precedence() {
    use UiLaunchMode::*;
    for default in [Simple, Full, Zen] {
        assert_eq!(selector_backend(Some(Simple), default), None);
        assert_eq!(selector_backend(Some(Full), default), Some(ShellMode::Full));
        assert_eq!(selector_backend(Some(Zen), default), Some(ShellMode::Zen));
        assert_eq!(
            selector_backend(None, default),
            (default != Simple).then_some(ShellMode::Zen)
        );
    }
}

fn switch(
    repo: &RepoContext,
    cwd: &Path,
    env: &WtEnv,
    yes: bool,
    base: &str,
    name: Option<&str>,
) -> Result<SwitchReport> {
    for _ in 0..8 {
        let branch = match name {
            Some(s) => s.to_owned(),
            None => vibe_wt::allocate_unique_petname(repo, &repo.list_worktrees()?, 32)?,
        };
        anyhow::ensure!(
            vibe_wt::is_valid_literal_branch_name(&branch),
            "invalid literal branch name"
        );
        let create = if name.is_none() {
            true
        } else {
            let result = repo.git(
                cwd,
                &[
                    "show-ref",
                    "--verify",
                    "--quiet",
                    &format!("refs/heads/{branch}"),
                ],
            )?;
            match result.status_code {
                Some(0) => false,
                Some(1) => true,
                _ => anyhow::bail!("cannot inspect local branch {branch}"),
            }
        };
        let opts = SwitchOptions {
            target: branch.clone(),
            create,
            require_new_branch: create,
            base: create.then(|| base.to_owned()),
            no_cd: true,
            yes,
            ..Default::default()
        };
        match run_switch(cwd, env, &opts) {
            Err(WtError::InvalidBranchName { name: n, reason })
                if name.is_none()
                    && n == branch
                    && reason.starts_with("branch already exists;") =>
            {
                continue;
            }
            Err(WtError::Git { stderr, .. })
                if name.is_none()
                    && stderr.contains(&format!("branch named '{branch}' already exists")) =>
            {
                continue;
            }
            other => return Ok(other?),
        }
    }
    anyhow::bail!("petname creation raced repeatedly; retry the launch")
}

fn ensure_unleased_readonly(
    git_common_dir: &Path,
    worktree_path: &Path,
    requesting_agent: &str,
) -> Result<()> {
    if let Some((rec, true)) =
        vibe_wt::lease::inspect_worktree_lease_readonly(git_common_dir, worktree_path)?
    {
        return Err(anyhow::Error::new(WtError::WorktreeLeased {
            worktree: rec.worktree_path.display().to_string(),
            agent: rec.agent,
            pid: rec.pid,
            since: rec.acquired_at_epoch_secs.to_string(),
            remedy: format!(
                "run `vibe agent {requesting_agent} +child` from that worktree instead"
            ),
        }));
    }
    Ok(())
}

pub(crate) fn launch_request(
    ctx: &Context,
    cwd: &Path,
    env: &WtEnv,
    yes: bool,
    request: Request,
) -> Result<i32> {
    launch_inner(ctx, cwd, env, yes, request).map_err(super::sanitize_wt_anyhow)
}
fn launch_inner(ctx: &Context, cwd: &Path, env: &WtEnv, yes: bool, req: Request) -> Result<i32> {
    let mut request = req;
    let interactive = worktree_exit::is_interactive_session(ctx);
    let resolved_cwd = match request.source_dir.as_deref() {
        Some(raw) => launch::resolve_explicit_dir(cwd, raw, "--source-dir")?,
        None => cwd.to_path_buf(),
    };
    let origin_cwd = cwd;
    let cwd = resolved_cwd.as_path();
    let mods = request.mods.clone();
    let agent_hint = request.name.as_deref().unwrap_or("agent");
    if request.dry_run {
        // RepoContext::discover records an audit file; preview must not even create that.
        let donor = target_dir(cwd, None)?;
        ensure!(!request.pick, "dry-run requires an explicit launcher name");
        let selected = match &mods.target {
            Target::Existing(s) => Some(target_dir(cwd, Some(s))?),
            Target::CreateAuto | Target::Picker | Target::Child { .. } => None,
            Target::CreateOrOpenNamed(s) => {
                let out = run_git(cwd, &["worktree", "list", "--porcelain", "-z"], &[], None)?;
                ensure!(out.success, "cannot list worktrees");
                parse_worktree_porcelain_z(&out.stdout)
                    .into_iter()
                    .find(|w| !w.is_prunable && w.branch.as_ref() == Some(s))
                    .map(|w| w.path)
            }
            _ => Some(donor.to_owned()),
        };
        return if let Some(target) = selected {
            let out = run_git(
                &target,
                &[
                    "--no-optional-locks",
                    "rev-parse",
                    "--path-format=absolute",
                    "--git-common-dir",
                ],
                &[],
                None,
            )?;
            ensure!(
                out.success,
                "cannot resolve Git common directory: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            let common_line = std::str::from_utf8(&out.stdout)?.trim_end_matches(['\n', '\r']);
            ensure_unleased_readonly(Path::new(common_line), &target, agent_hint)?;
            let is_primary =
                worktree_exit::is_primary_worktree_readonly(Path::new(common_line), &target)?;
            admit_existing(&target, is_primary, &mods, interactive)?;
            Ok(start(ctx, origin_cwd, &target, request, None)?.code)
        } else {
            let (source, kind) = launch::resolve_source_project(
                origin_cwd,
                &donor,
                request.vibe_dir.as_deref(),
                "pending",
            )?;
            Ok(launch::launch_at(
                ctx,
                &donor,
                &source,
                kind,
                Some(&donor),
                request,
                LaunchDisposition::Wait,
                None,
            )?
            .code)
        };
    }
    let repo = RepoContext::discover(cwd)?;
    let donor = repo
        .worktree_root
        .as_deref()
        .context("launch requires a calling worktree")?;
    let mut base = repo.git_checked(cwd, &["symbolic-ref", "--short", "HEAD"])?;
    let mut oid = vibe_wt::branch_oid(&repo, &base)?;
    let target = if mods.target == Target::Picker {
        use crate::commands::{files::resolve_ui_mode, workspace_tui};
        ensure!(
            !ctx.is_unattended()
                && !ctx.is_quiet()
                && !ctx.is_json()
                && !ctx.is_plain()
                && io::stdin().is_terminal(),
            "+wtui requires an interactive terminal"
        );
        let backend = selector_backend(mods.selector_mode, resolve_ui_mode(mods.selector_mode)?);
        if let Some(mode) = backend {
            ensure!(
                io::stdout().is_terminal(),
                "+wtui requires an interactive terminal on stdout"
            );
            match workspace_tui::run_worktree_selector(
                donor.to_owned(),
                mode,
                repo.git_common_dir.clone(),
                env.offline,
            )? {
                Some(workspace_tui::SelectorChoice::Existing(path)) => {
                    Target::Existing(path.to_str().context("non-UTF8 picker path")?.into())
                }
                Some(workspace_tui::SelectorChoice::CreateAuto) => Target::CreateAuto,
                Some(workspace_tui::SelectorChoice::CreateNamed(name)) => {
                    Target::CreateOrOpenNamed(name)
                }
                None => return Ok(0),
            }
        } else {
            ensure!(
                io::stderr().is_terminal(),
                "+wtui requires an interactive terminal on stderr"
            );
            use vibe_wt::picker::{
                PickerCapabilities, PickerOutcome, run_picker_with_capabilities,
            };
            match run_picker_with_capabilities(
                cwd,
                env,
                vibe_wt::display::DisplayPolicy::Rich,
                PickerCapabilities::selector_only(),
                &|_| Default::default(),
            )? {
                PickerOutcome::Switch(path) => {
                    Target::Existing(path.to_str().context("non-UTF8 picker path")?.into())
                }
                PickerOutcome::Create(name) => Target::CreateOrOpenNamed(name),
                _ => return Ok(0),
            }
        }
    } else {
        mods.target.clone()
    };
    let mut family = None;
    let (path, dir_created, branch_created, wanted) = match target {
        Target::CreateAuto | Target::CreateOrOpenNamed(_) => {
            let name = if let Target::CreateOrOpenNamed(s) = &target {
                if let Some(existing) = repo.list_worktrees()?.into_iter().find(|w| {
                    !w.is_bare && !w.is_prunable && w.branch.as_deref() == Some(s.as_str())
                }) {
                    ensure_unleased_readonly(&repo.git_common_dir, &existing.path, agent_hint)?;
                }
                Some(s.as_str())
            } else {
                None
            };
            let r = switch(&repo, cwd, env, yes, &base, name)?;
            (r.target_path, r.created, r.branch_created, r.branch)
        }
        Target::Child {
            name,
            transfer_dirty,
        } => {
            let report = run_switch(
                cwd,
                env,
                &SwitchOptions {
                    target: name.unwrap_or_default(),
                    child: true,
                    create: true,
                    no_cd: true,
                    yes,
                    no_stash: !transfer_dirty,
                    require_new_branch: true,
                    defer_family_publish: true,
                    ..Default::default()
                },
            )?;
            let op = report
                .pending_op_id
                .as_deref()
                .context("missing deferred child operation")?;
            let mut publish = || -> Result<_> {
                let parent_id = report
                    .parent_family_id
                    .as_ref()
                    .context("missing parent ID")?;
                let snapshot = vibe_wt::family::FamilyStore::new(&repo.git_common_dir).read()?;
                let parent = snapshot
                    .nodes
                    .get(parent_id)
                    .context("parent disappeared during acquisition")?;
                base = report
                    .parent_branch
                    .clone()
                    .context("missing verified parent branch")?;
                oid = report
                    .parent_oid
                    .clone()
                    .context("missing verified parent OID")?;
                ensure!(
                    parent.branch.as_ref() == Some(&base),
                    "parent branch changed during acquisition"
                );
                super::hydrate::hydrate_protected(
                    Some(donor),
                    &report.target_path,
                    None,
                    &report.protected_paths,
                )?;
                let node = vibe_wt::finalize_pending_child(
                    &repo,
                    op,
                    report.transfer_mode.context("missing transfer mode")?,
                )?;
                Ok((node.id, parent_id.clone(), parent.parent_id.clone()))
            };
            family = Some(match publish() {
                Ok(ids) => ids,
                Err(error) => {
                    vibe_wt::mark_pending_child_partial(&repo, op).context(format!(
                        "child retained after acquisition failure: {error:#}"
                    ))?;
                    return Err(error);
                }
            });
            (
                report.target_path,
                report.created,
                report.branch_created,
                report.branch,
            )
        }
        Target::Existing(ref s) => {
            let p = target_dir(cwd, Some(s))?;
            ensure_unleased_readonly(&repo.git_common_dir, &p, agent_hint)?;
            (p, false, false, None)
        }
        _ => {
            ensure_unleased_readonly(&repo.git_common_dir, donor, agent_hint)?;
            (donor.to_owned(), false, false, None)
        }
    };
    let path = vibe_wt::strip_verbatim_prefix(&path);
    let worktrees = repo.list_worktrees()?;
    let entry = worktrees
        .iter()
        .find(|w| w.path == path && !w.is_bare && !w.is_prunable)
        .context("not a registered worktree")?;
    let branch = entry
        .branch
        .clone()
        .context("detached worktree has no launch branch")?;
    ensure!(
        wanted.as_ref().is_none_or(|n| n == &branch),
        "worktree changed during acquisition"
    );
    let (child_family_id, parent_family_id, parent_parent_id) = family
        .map_or((None, None, None), |(child, parent, edge)| {
            (Some(child), Some(parent), edge)
        });
    let is_primary = worktree_exit::is_primary_worktree_entry(repo.is_bare, &repo.repo_root, &path);
    let lease = WorktreeLease {
        child_family_id,
        parent_family_id,
        parent_parent_id,
        path,
        branch,
        launch_base_branch: base,
        launch_base_oid: oid,
        dir_created,
        branch_created,
        is_primary,
    };
    lease.admit(&mods, interactive)?;
    ensure_unleased_readonly(&repo.git_common_dir, &lease.path, agent_hint)?;
    if request.pick {
        let settings = crate::commands::app::global::settings_root()?;
        let config = vibe_app::AgentsConfig::load(&settings).map_err(vibe_app::AppError::from)?;
        let launchers = crate::commands::agent::launchers::resolve_all(&settings, &config)?;
        let names = launchers.iter().map(|l| &l.name).collect::<Vec<_>>();
        let Some(i) = dialoguer::Select::new()
            .with_prompt("Launch agent")
            .items(&names)
            .interact_opt()?
        else {
            return Ok(0);
        };
        request.name = Some(names[i].clone());
    }
    let active_agent_lease = vibe_wt::lease::acquire_agent_session_lease(
        &repo.git_common_dir,
        &lease.path,
        Some(&lease.branch),
        request.name.as_deref().unwrap_or("agent"),
    )?;
    if lease.dir_created && lease.child_family_id.is_none() {
        super::hydrate::hydrate(Some(donor), &lease.path, None)?;
    }
    lease.verify(&repo)?;
    let terminal = TerminalState::capture()?;
    let lease_owners = env.merged_lease_owners(active_agent_lease.owner_proof());
    let outcome = start(ctx, origin_cwd, &lease.path, request, Some(&lease_owners));
    let restore_res = terminal.restore();
    active_agent_lease.release();
    restore_res?;
    worktree_exit::finish(ctx, &repo, env, yes, &lease, &mods, outcome?)
}

// A child which exits abnormally can leave the controlling terminal in raw mode.
struct TerminalState(Option<String>);
impl TerminalState {
    fn capture() -> Result<Self> {
        #[cfg(unix)]
        if io::stdin().is_terminal() {
            let o = std::process::Command::new("stty")
                .arg("-g")
                .stdin(std::process::Stdio::inherit())
                .output()?;
            ensure!(o.status.success(), "cannot capture terminal state");
            return Ok(Self(Some(String::from_utf8(o.stdout)?.trim().to_owned())));
        }
        Ok(Self(None))
    }
    fn restore(self) -> Result<()> {
        if let Some(mode) = self.0 {
            ensure!(
                std::process::Command::new("stty")
                    .arg(mode)
                    .status()?
                    .success(),
                "cannot restore terminal state"
            );
        }
        Ok(())
    }
}

fn start(
    ctx: &Context,
    origin_cwd: &Path,
    target: &Path,
    request: Request,
    lease_owners: Option<&str>,
) -> Result<launch::ChildOutcome> {
    let (source, kind) =
        launch::resolve_source_project(origin_cwd, target, request.vibe_dir.as_deref(), "none")?;
    launch::launch_at(
        ctx,
        target,
        &source,
        kind,
        None,
        request,
        LaunchDisposition::Wait,
        lease_owners,
    )
}

pub(crate) fn admit_existing(
    path: &Path,
    is_primary: bool,
    mods: &WorktreeMods,
    interactive: bool,
) -> Result<()> {
    if mods.explicit_strategy {
        ensure!(
            mods.strategy != Strategy::Remove && !mods.force_merge,
            "refusing destructive exit strategy before launch: primary or borrowed worktree {} is not run-owned",
            path.display()
        );
        if mods.strategy == Strategy::Merge {
            ensure!(
                !is_primary,
                "refusing destructive exit strategy before launch: primary worktree {} cannot be merged on exit",
                path.display()
            );
            ensure!(
                interactive,
                "refusing +merge on borrowed worktree {} before launch in non-interactive mode; run interactively to confirm or use +child",
                path.display()
            );
        }
    }
    Ok(())
}

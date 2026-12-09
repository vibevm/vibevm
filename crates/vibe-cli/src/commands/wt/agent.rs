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
    _env: &WtEnv,
    _yes: bool,
    _offline: bool,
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
    launch_request(ctx, cwd, Request::parse(words, true)?)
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
}
pub(crate) fn launch_request(ctx: &Context, cwd: &Path, mut request: Request) -> Result<i32> {
    let target = target_dir(cwd, request.worktree.as_deref())?;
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
    let mut source = None;
    if !target.join("vibe.toml").try_exists()?
        && let Some(settings) = vibe_core::settings::settings_dir()
    {
        source = vibe_workspace::user_project::stealth::resolve_stealth_override_for_path(
            &settings, &target,
        )?;
    }
    let kind = if source.is_some() {
        "stealth-override"
    } else if target.join("vibe.toml").is_file() {
        "in-repo"
    } else {
        "none"
    };
    let outcome = launch::launch_at(
        ctx,
        &target,
        source.as_deref().unwrap_or(&target),
        kind,
        request,
        LaunchDisposition::Wait,
    )?;
    if outcome.interrupted {
        ctx.diagnostic("agent interrupted; worktree retained");
    }
    Ok(outcome.code)
}

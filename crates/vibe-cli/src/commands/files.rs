#![deny(unsafe_code)]
//! CLI entry points resolve launch preferences before requiring a repository or terminal.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::{
    prefs,
    tree::tui::settings::ui_prefs::{self, UiLaunchMode},
    workspace_tui::{self, LaunchEntry, NavIntent, Screen, ShellMode},
};
use crate::{
    cli::files::{FilesArgs, LaunchArgs},
    output::Context,
};
use anyhow::{Result, ensure};
use std::{
    io::IsTerminal,
    path::{Path, PathBuf},
};

pub(super) fn mode(args: &LaunchArgs, root: &Path) -> Result<Option<UiLaunchMode>> {
    let loaded = prefs::load(root)?;
    if let Some(value) = args.default_mode.as_deref().and_then(UiLaunchMode::parse) {
        let result = ui_prefs::write_default_mode_l1(&loaded.paths, value)?;
        if let Some(layer) = result.shadowed_by {
            eprintln!("Startup mode saved but overridden by {layer:?}");
        }
        return Ok(None);
    }
    let resolved = vibe_settings::resolver::resolve(
        loaded.raw,
        &loaded.schema,
        Default::default(),
        Default::default(),
    );
    Ok(Some(
        args.launch_mode
            .as_deref()
            .and_then(UiLaunchMode::parse)
            .unwrap_or_else(|| ui_prefs::read_ui_prefs(&resolved).0),
    ))
}

pub(crate) fn resolve_ui_mode(explicit: Option<UiLaunchMode>) -> Result<UiLaunchMode> {
    if let Some(mode) = explicit {
        return Ok(mode);
    }
    let loaded = prefs::load(Path::new("."))?;
    let resolved = vibe_settings::resolver::resolve(
        loaded.raw,
        &loaded.schema,
        Default::default(),
        Default::default(),
    );
    Ok(ui_prefs::read_ui_prefs(&resolved).0)
}

pub(super) fn require_terminal(ctx: &Context) -> Result<()> {
    ensure!(
        !ctx.is_json()
            && !ctx.is_unattended()
            && std::io::stdin().is_terminal()
            && std::io::stdout().is_terminal(),
        "Interactive mode requires a terminal"
    );
    Ok(())
}
pub(super) fn worktrees(path: &Path, mode: UiLaunchMode, offline: bool) -> Result<()> {
    let path = path.canonicalize()?;
    let repo = vibe_wt::RepoContext::discover(&path)?;
    workspace_tui::run_with_entry(LaunchEntry {
        screen: Screen::Worktrees,
        mode: shell_mode(mode),
        root: path.clone(),
        selected: None,
        offline,
        intent: NavIntent::FocusWorktree {
            common_dir: repo.git_common_dir,
            path,
        },
    })
}
pub(super) fn shell_mode(mode: UiLaunchMode) -> ShellMode {
    if mode == UiLaunchMode::Zen {
        ShellMode::FullScreen
    } else {
        ShellMode::Full
    }
}

pub(crate) fn run(ctx: &Context, args: FilesArgs, offline: bool) -> Result<()> {
    let cwd = std::env::current_dir()?;
    let Some(mode) = mode(&args.launch, &cwd)? else {
        return Ok(());
    };
    ensure!(
        mode != UiLaunchMode::Simple || args.right.is_none(),
        "Two panes require +full/+zen"
    );
    let directory = |p: PathBuf| -> Result<PathBuf> {
        let p = cwd.join(p);
        ensure!(p.is_dir(), "not a directory: {}", p.display());
        Ok(p.canonicalize()?)
    };
    let left = directory(args.left.unwrap_or_else(|| cwd.clone()))?;
    let right = args.right.map(directory).transpose()?;
    require_terminal(ctx)?;
    if args.printwd.is_none()
        && mode == UiLaunchMode::Simple
        && vibe_wt::RepoContext::discover(&left).is_ok()
    {
        return simple_picker(ctx, &left, offline);
    }
    let intent = if mode == UiLaunchMode::Simple {
        NavIntent::SingleFiles(left.clone())
    } else {
        NavIntent::OpenFiles {
            left: left.clone(),
            right,
        }
    };
    workspace_tui::run_files(
        args.printwd,
        LaunchEntry {
            screen: Screen::Files,
            root: left,
            selected: None,
            offline,
            mode: shell_mode(mode),
            intent,
        },
    )
}

pub(super) fn simple_picker(ctx: &Context, path: &Path, offline: bool) -> Result<()> {
    use clap::Parser;
    let command = vibe_wt::WtCli::try_parse_from(["vwt", "switch"])?.command;
    let code = super::wt::run(
        ctx,
        crate::cli::wt::WtArgs {
            chdir: Some(path.into()),
            config: None,
            yes: false,
            launch: Default::default(),
            command: Some(command),
        },
        offline,
    )?;
    ensure!(code == 0, "Worktree picker exited with status {code}");
    Ok(())
}

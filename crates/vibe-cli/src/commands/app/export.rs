//! `vibe app launchers --export-system | --remove-system` (PROP-059
//! `#launcher-runtime`): where the platform keeps the user's menu entries
//! and how an entry starts a launcher are decided here, at the CLI
//! boundary; `vibe-app` writes, records and prunes.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime");

use std::path::Path;

use anyhow::{Context, Result};
use vibe_app::{
    ApplicationExported, ExportOptions, ExportRequest, LauncherMode, LauncherScope, SystemPlatform,
    SystemTargets,
};

use super::global::launchers::effective_launcher_mode;
use super::home::AppHome;
use crate::cli::ExportLauncherFlags;
use crate::output;

/// The flags of one projection call.
pub(super) struct Selection<'a> {
    pub remove: bool,
    pub collection: Option<&'a str>,
    pub project_root: Option<&'a Path>,
    pub dry_run: bool,
    pub launchers: &'a ExportLauncherFlags,
}

pub(super) fn system(
    ctx: &output::Context,
    app_home: &AppHome,
    selection: Selection<'_>,
) -> Result<()> {
    let targets = export_targets(app_home)?;
    let user_config = vibe_core::user_config::UserConfig::load()?;
    let mode = effective_launcher_mode(selection.launchers.launcher_mode, &user_config.launchers);
    let scope = if selection
        .launchers
        .system_override()
        .or(user_config.launchers.system)
        .unwrap_or(false)
    {
        LauncherScope::System
    } else {
        LauncherScope::User
    };
    let options = build_options(&targets.platform, mode, scope);
    let settings = app_home.settings();
    let answer = if selection.remove {
        vibe_app::remove_system_with_options(settings, &targets, &options, selection.dry_run)?
    } else {
        vibe_app::export_system_with_options(
            &ExportRequest {
                settings,
                targets: &targets,
                collection: selection.collection,
                project_root: selection.project_root,
                dry_run: selection.dry_run,
            },
            &options,
        )?
    };
    render(ctx, &answer)
}

/// Build [`ExportOptions`] with host machine-wide roots populated when
/// `scope == LauncherScope::System`.
pub(super) fn build_options(
    platform: &SystemPlatform,
    mode: LauncherMode,
    scope: LauncherScope,
) -> ExportOptions {
    let mut options = ExportOptions::default().with_scope(scope).with_mode(mode);
    if scope == LauncherScope::System {
        let roots = super::facts::system_wide_roots(platform);
        if let Some(root) = roots.menu_root {
            options = options.with_system_menu_root(root);
        }
        if let Some(dir) = roots.cli_dir {
            options = options.with_system_cli_dir(dir);
        }
        if let Some(dir) = roots.libexec_dir {
            options = options.with_system_libexec_dir(dir);
        }
    }
    options
}

/// The platform's entry directory and the command line an entry runs: this
/// very `vibe`, told which home to start from — the settings root through
/// `VIBE_SETTINGS` (a desktop session does not carry the caller's
/// environment), or the project through `--path`.
pub(super) fn export_targets(app_home: &AppHome) -> Result<SystemTargets> {
    let root = super::facts::system_entries_root().context(
        "the platform's menu-entry directory is unknown; set HOME (or APPDATA on Windows)",
    )?;
    let exe = std::env::current_exe().context("locating the running vibe executable")?;
    let exe = exe.display().to_string();
    let start = match app_home {
        AppHome::Project { root, .. } => vec![
            exe,
            "app".into(),
            "start".into(),
            "--path".into(),
            root.display().to_string(),
        ],
        AppHome::User(settings) if cfg!(windows) => {
            // A shortcut carries no environment of its own: it starts the
            // home `vibe` finds by default.
            let _ = settings;
            vec![exe, "app".into(), "start".into(), "-g".into()]
        }
        AppHome::User(settings) => vec![
            "env".into(),
            format!("VIBE_SETTINGS={}", settings.path().display()),
            exe,
            "app".into(),
            "start".into(),
            "-g".into(),
        ],
    };
    Ok(SystemTargets {
        platform: SystemTargets::host_platform(),
        root,
        start,
    })
}

fn render(ctx: &output::Context, answer: &ApplicationExported) -> Result<()> {
    if ctx.is_json() {
        return ctx.emit_json(answer);
    }
    let verb = if answer.dry_run {
        "would write"
    } else {
        "wrote"
    };
    for entry in &answer.entries {
        println!("{verb} {} ({})", entry.name, entry.key);
        if !ctx.is_quiet() {
            for path in &entry.paths {
                println!("  {path}");
            }
        }
    }
    let gone = if answer.dry_run {
        "would remove"
    } else {
        "removed"
    };
    for path in &answer.removed {
        println!("{gone} {path}");
    }
    ctx.summary(&format!(
        "{} system entr{} for {}",
        answer.entries.len(),
        if answer.entries.len() == 1 {
            "y"
        } else {
            "ies"
        },
        answer.home
    ));
    Ok(())
}

//! Launcher mode/scope precedence, auto system-launcher export, and
//! post-install helpers split out of `commands/app/global.rs`
//! (`PROP-059#launcher-runtime`).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime");

use std::path::Path;

use anyhow::{Result, bail};
use vibe_app::{ExportRequest, Index, Installation, LauncherMode, LauncherScope, SettingsRoot};
use vibe_core::user_config::{LauncherModeConfig, LaunchersConfig, UserConfig};

use super::super::export::{build_options, export_targets};
use super::super::home::AppHome;
use crate::cli::{AppLauncherFlags, InstallArgs, LauncherModeArg};
use crate::output;

/// Resolve effective launcher mode using `CLI > config.toml > site-profile.toml > Binary`.
pub(crate) fn effective_launcher_mode(
    cli: Option<LauncherModeArg>,
    config: &LaunchersConfig,
) -> LauncherMode {
    if let Some(mode) = cli {
        return mode.into();
    }
    match config.effective_mode() {
        LauncherModeConfig::Binary => LauncherMode::Binary,
        LauncherModeConfig::Script => LauncherMode::Script,
    }
}

/// Resolve effective launcher mode against the loaded user + site configuration.
pub(crate) fn effective_mode_from_user_config(
    cli: Option<LauncherModeArg>,
) -> Result<LauncherMode> {
    if let Some(mode) = cli {
        return Ok(mode.into());
    }
    let user_config = UserConfig::load()?;
    Ok(effective_launcher_mode(None, &user_config.launchers))
}

/// Decide whether an installed application should auto-export system-wide
/// launchers using the exact precedence ladder
/// `CLI > config.toml > site-profile.toml > launcher vibe.toml > app vibe.toml > false`.
pub(crate) fn should_auto_export_system(
    cli_override: Option<bool>,
    config: &LaunchersConfig,
    installation: &Installation,
) -> bool {
    if installation.launchers.is_empty() {
        return config.effective_system(cli_override, None, installation.system_launcher);
    }
    installation.launchers.iter().any(|launcher| {
        config.effective_system(
            cli_override,
            launcher.system_launcher,
            installation.system_launcher,
        )
    })
}

/// Auto-export machine-wide system launchers after `install -g` / `update -g`
/// whenever effective system scope resolves to `true`.
pub(crate) fn auto_export_system(
    settings: &SettingsRoot,
    installed_key: &str,
    flags: &AppLauncherFlags,
) -> Result<()> {
    let user_config = UserConfig::load()?;
    let index = Index::load(settings)?;
    let Some(installation) = index.installations.get(installed_key) else {
        return Ok(());
    };
    if !should_auto_export_system(
        flags.system_override(),
        &user_config.launchers,
        installation,
    ) {
        return Ok(());
    }
    let app_home = AppHome::User(settings.clone());
    let targets = export_targets(&app_home)?;
    let mode = effective_launcher_mode(flags.launcher_mode, &user_config.launchers);
    let options = build_options(&targets.platform, mode, LauncherScope::System);
    vibe_app::export_system_with_options(
        &ExportRequest {
            settings,
            targets: &targets,
            collection: None,
            project_root: None,
            dry_run: false,
        },
        &options,
    )?;
    Ok(())
}

/// Refuse project-only flags on `vibe install -g`; application flags such as
/// `--launcher-mode`, `--system-launcher`, and `--no-system-launcher` are admitted.
pub(super) fn reject_project_only_install_flags(args: &InstallArgs) -> Result<()> {
    if args.path != Path::new(".")
        || args.language.is_some()
        || !args.features.is_empty()
        || args.no_default_features
        || args.all_features
        || args.exact
        || args.auth_required
        || args.solver.is_some()
        || args.prefer_embedded
        || args.no_prefer_embedded
        || args.no_default_registry
        || args.embedded_short_circuit
        || args.prefer_local
        || args.no_prefer_local
        || args.git.is_some()
        || args.tag.is_some()
        || args.branch.is_some()
        || args.rev.is_some()
        || args.git_auth.is_some()
        || args.git_token_env.is_some()
        || args.trace_compile
    {
        bail!("global install received project-only package flags");
    }
    Ok(())
}

/// Where the apply resolves the new version's package tree from, and
/// which lists it was told to leave out.
#[derive(Clone, Copy)]
pub(crate) struct ExtrasAfter<'a> {
    pub selected: &'a vibe_app::ResolvedPackage,
    pub registry: Option<&'a Path>,
    pub embedded: Option<&'a Path>,
    pub offline: bool,
    pub no_extras: bool,
}

/// The apply after a successful `install -g` / `update -g`, if this one
/// placed a slot version the home did not hold (PROP-075 `#SLOT-EXTRAS`).
pub(crate) fn apply_extras(
    ctx: &output::Context,
    settings: &SettingsRoot,
    before: &std::collections::BTreeSet<String>,
    outcome: &vibe_app::Outcome,
    after: ExtrasAfter<'_>,
) {
    if before.contains(&outcome.key) {
        return;
    }
    super::super::extras::after_install(
        ctx,
        settings,
        &super::super::extras::AfterInstall {
            selected: after.selected,
            slot: &outcome.slot,
            key: &outcome.key,
            registry: after.registry,
            embedded: after.embedded,
            offline: after.offline,
            no_extras: after.no_extras,
        },
    );
}

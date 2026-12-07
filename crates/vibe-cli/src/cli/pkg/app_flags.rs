//! Application launcher emission and system-scope flags flattened onto
//! `vibe install` and `vibe update` (`PROP-059#launcher-runtime`).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime");

use crate::cli::LauncherModeArg;

/// Launcher mode and system-registration overrides for `vibe install -g` and
/// `vibe update -g`.
#[derive(Debug, Clone, Default, clap::Args)]
pub struct AppLauncherFlags {
    /// Emission format for generated application wrappers and exported
    /// launchers (`binary` native `exe-runner` default, or `script` managed shim).
    #[arg(long, value_enum, value_name = "MODE")]
    pub launcher_mode: Option<LauncherModeArg>,

    /// Register machine-wide system launchers after installation or update.
    #[arg(long, conflicts_with = "no_system_launcher")]
    pub system_launcher: bool,

    /// Do not register machine-wide system launchers even when configured in
    /// `config.toml`, `site-profile.toml`, or the package manifest.
    #[arg(long, conflicts_with = "system_launcher")]
    pub no_system_launcher: bool,
}

impl AppLauncherFlags {
    /// Explicit CLI override for system-launcher registration, if either flag was set.
    pub fn system_override(&self) -> Option<bool> {
        if self.system_launcher {
            Some(true)
        } else if self.no_system_launcher {
            Some(false)
        } else {
            None
        }
    }
}

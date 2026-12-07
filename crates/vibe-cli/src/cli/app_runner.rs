//! Argument schema for `vibe app runner <convert|inspect|create>` and the
//! launcher-mode/scope flags of `vibe app launchers --export-system`
//! (`PROP-059#launcher-runtime`).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime");

use std::path::PathBuf;

/// Emission format for generated launchers (`binary` native `exe-runner` or
/// `script` lossless managed shim).
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum LauncherModeArg {
    /// Compiled native `exe-runner` binary with patched static config slot.
    Binary,
    /// Lossless managed POSIX `/bin/sh` or Windows `.cmd` script.
    Script,
}

impl From<LauncherModeArg> for vibe_app::LauncherMode {
    fn from(value: LauncherModeArg) -> Self {
        match value {
            LauncherModeArg::Binary => Self::Binary,
            LauncherModeArg::Script => Self::Script,
        }
    }
}

/// Launcher scope and format flags flattened onto `vibe app launchers`.
#[derive(Debug, Clone, Default, clap::Args)]
pub struct ExportLauncherFlags {
    /// Emission format for exported OS launchers (`binary` or `script`).
    #[arg(long, value_enum, value_name = "MODE")]
    pub launcher_mode: Option<LauncherModeArg>,

    /// Export or remove machine-wide system launchers instead of user-scope entries.
    #[arg(long, conflicts_with = "no_system_launcher")]
    pub system_launcher: bool,

    /// Keep export or removal in user scope even when config/site-profile sets `system = true`.
    #[arg(long, conflicts_with = "system_launcher")]
    pub no_system_launcher: bool,
}

impl ExportLauncherFlags {
    /// Explicit CLI override for system-wide scope, if either flag was passed.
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

/// `vibe app runner` — inspect, create, and losslessly convert `exe-runner`
/// binaries and managed launcher scripts (`PROP-059#launcher-runtime`).
#[derive(Debug, clap::Args)]
pub struct AppRunnerArgs {
    #[command(subcommand)]
    pub command: RunnerCommand,
}

#[derive(Debug, clap::Subcommand)]
pub enum RunnerCommand {
    /// Convert managed application launchers or a standalone launcher file
    /// (`--path <FILE>`) losslessly between `binary` and `script`.
    Convert {
        /// Installed package whose wrappers, exported launchers and PATH
        /// proxies are converted; omitted with `--all` or `--path <FILE>`.
        #[arg(conflicts_with = "all")]
        package: Option<String>,

        /// Convert every managed launcher across the selected application home.
        #[arg(long)]
        all: bool,

        /// Target launcher format (`binary` or `script`).
        #[arg(long, value_enum, value_name = "MODE")]
        to: LauncherModeArg,

        /// Overwrite managed launchers whose live SHA-256 differs from their receipt.
        #[arg(long)]
        force: bool,

        /// Plan conversions and verify safety without writing to disk.
        #[arg(long)]
        dry_run: bool,
    },

    /// Inspect a patched `exe-runner` binary or lossless managed vibe script.
    Inspect {
        /// Launcher file on disk to inspect.
        file: PathBuf,
    },

    /// Create a standalone `exe-runner` binary or lossless managed script.
    Create {
        /// Target executable path (may contain `$exe_dir` or be relative with `--relative`).
        #[arg(long, value_name = "PATH")]
        target: String,

        /// Output launcher file path.
        #[arg(long, value_name = "FILE")]
        out: PathBuf,

        /// Fixed argument prepended before caller arguments; repeatable.
        #[arg(long = "arg", value_name = "ARG", allow_hyphen_values = true)]
        args: Vec<String>,

        /// Environment variable `KEY=VALUE` set for the child; repeatable.
        #[arg(long = "env", value_name = "K=V", value_parser = parse_env_pair)]
        env: Vec<(String, String)>,

        /// Environment variable name removed from the child environment; repeatable.
        #[arg(long = "unset-env", value_name = "K")]
        unset_env: Vec<String>,

        /// Directory prepended to `PATH` before executing target; repeatable.
        #[arg(long = "path-prepend", value_name = "DIR")]
        path_prepend: Vec<String>,

        /// Working directory for the child process.
        #[arg(long, value_name = "DIR")]
        cwd: Option<String>,

        /// Explicit icon file (`.ico` / `.png` / `.svg` / `.icns`) for the icon cascade.
        #[arg(long, value_name = "PATH")]
        icon: Option<PathBuf>,

        /// Emit a GUI-subsystem launcher on Windows (suppressing console windows).
        #[arg(long)]
        gui: bool,

        /// Resolve relative `--target` (and relative `--cwd`) against the launcher's directory.
        #[arg(long)]
        relative: bool,

        /// Output format (`binary` native `exe-runner` default, or `script` managed shim).
        #[arg(
            long,
            value_enum,
            value_name = "FORMAT",
            default_value_t = LauncherModeArg::Binary
        )]
        format: LauncherModeArg,
    },
}

fn parse_env_pair(raw: &str) -> Result<(String, String), String> {
    match raw.split_once('=') {
        Some((key, value)) if !key.is_empty() => Ok((key.to_owned(), value.to_owned())),
        _ => Err(format!("`{raw}` is not KEY=VALUE")),
    }
}

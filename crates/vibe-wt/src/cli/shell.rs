//! Shell initialization and explicit profile write consent.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use crate::shell::ShellKind;
use clap::Args;

/// Arguments for `vwt shell-init`.
///
/// ```
/// use clap::Parser;
/// use vibe_wt::cli::WtCli;
///
/// let cli = WtCli::try_parse_from(["vwt", "shell-init", "pwsh", "--cmd", "vwt"]).unwrap();
/// assert!(!cli.json);
/// ```
#[derive(Debug, Clone, Args)]
#[command(long_about = None)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct ShellInitArgs {
    /// Target shell (`bash`, `zsh`, `fish`, or `pwsh`).
    #[arg(value_enum)]
    pub shell: ShellKind,
    /// Command wrapper function name (default: `vwt`).
    #[arg(long = "cmd", default_value = "vwt")]
    pub cmd: String,
    /// Executable invoked by the wrapper and completion helper (default: `vwt`).
    #[arg(long = "bin", default_value = "vwt")]
    pub bin: String,
}

/// Select a shell operation.
///
/// ```
/// use clap::Parser;
/// use vibe_wt::cli::WtCli;
/// assert!(WtCli::try_parse_from(["vwt", "shell", "install", "bash"]).is_ok());
/// ```
#[derive(Debug, Clone, clap::Args)]
#[command(long_about = None)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct ShellArgs {
    /// Operation to perform.
    #[command(subcommand)]
    pub action: ShellSubcommand,
}

/// Operations available under `shell`.
///
/// ```
/// use clap::Parser;
/// use vibe_wt::cli::WtCli;
/// assert!(WtCli::try_parse_from(["vwt", "shell", "install", "bash"]).is_ok());
/// ```
#[derive(Debug, Clone, clap::Subcommand)]
#[command(long_about = None)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub enum ShellSubcommand {
    /// Print shell integration code.
    Init(ShellInitArgs),
    /// Install the managed shell integration.
    Install(ProfileArgs),
    /// Remove the managed shell integration.
    Uninstall(ProfileArgs),
}

/// Preview or apply a managed shell profile change.
///
/// ```
/// use clap::Parser;
/// use vibe_wt::cli::WtCli;
/// assert!(WtCli::try_parse_from(["vwt", "shell", "install", "powershell", "--dry-run"]).is_ok());
/// ```
#[derive(Debug, Clone, clap::Args)]
#[command(long_about = None)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct ProfileArgs {
    /// Shell to configure (bash, zsh, fish, powershell).
    #[arg(value_parser = parse_shell)]
    pub shell: Option<ShellKind>,
    /// Preview changes without modifying anything.
    #[arg(long, conflicts_with = "apply")]
    pub dry_run: bool,
    /// Authorize modification of the shell profile.
    #[arg(long)]
    pub apply: bool,
    /// Override the shell profile path.
    #[arg(long)]
    pub profile: Option<std::path::PathBuf>,
}

pub(super) fn parse_shell(s: &str) -> Result<ShellKind, crate::WtError> {
    s.parse()
}

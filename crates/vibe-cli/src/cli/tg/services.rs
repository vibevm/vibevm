specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#root");

use super::*;
#[derive(Debug, Args)]
pub struct TgCacheArgs {
    #[command(subcommand)]
    pub command: TgCacheSubcommand,
}

#[derive(Debug, Subcommand)]
pub enum TgCacheSubcommand {
    /// Clear disposable history cache (never logs out, deletes keys, or touches Telegram).
    Clear {
        /// Clear cache only for one account (omit to clear all accounts' history caches).
        #[arg(long)]
        account: Option<String>,
        /// Clear cache only for one peer ID under `--account` (or current default).
        #[arg(long)]
        peer: Option<String>,
    },
}

#[derive(Debug, Args)]
#[command(
    after_help = "Examples:\n  vibe tg daemon start --confirm-mode tty\n  vibe tg daemon status\n  vibe tg daemon stop\n  vibe tg daemon stop-all --force"
)]
pub struct TgDaemonArgs {
    #[command(subcommand)]
    pub command: TgDaemonCommand,
}
#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum DaemonMode {
    Auto,
    Gui,
    #[value(alias = "tui")]
    Tty,
    DenyAll,
}
impl DaemonMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Gui => "gui",
            Self::Tty => "tty",
            Self::DenyAll => "deny-all",
        }
    }
}
#[derive(Debug, Subcommand)]
pub enum TgDaemonCommand {
    Start {
        #[arg(long,value_enum,default_value_t=DaemonMode::Auto)]
        confirm_mode: DaemonMode,
    },
    Status,
    Stop {
        #[arg(long)]
        force: bool,
    },
    Kill,
    StopAll {
        #[arg(long)]
        force: bool,
    },
    #[command(hide = true)]
    Serve {
        #[arg(long)]
        settings_dir: PathBuf,
        #[arg(long,value_enum,default_value_t=DaemonMode::Auto)]
        confirm_mode: DaemonMode,
    },
}

//! Hidden maintenance protocols.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use clap::{Args, Subcommand};
use std::path::PathBuf;

/// Arguments for hidden `vwt internal` maintenance commands.
///
/// ```
/// use clap::Parser;
/// use vibe_wt::cli::WtCli;
///
/// let cli = WtCli::try_parse_from(["vwt", "internal", "_drain-trash", "--git-common-dir", "/tmp/.git"]).unwrap();
/// assert!(!cli.json);
/// ```
#[derive(Debug, Clone, Args)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct InternalArgs {
    /// Hidden internal action.
    #[command(subcommand)]
    pub action: InternalSubcommand,
}

/// Hidden internal subcommands.
///
/// ```
/// use vibe_wt::cli::InternalSubcommand;
///
/// let _ = std::any::type_name::<InternalSubcommand>();
/// ```
#[derive(Debug, Clone, Subcommand)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub enum InternalSubcommand {
    /// Complete an argument without performing network or repository mutations.
    Complete {
        #[arg(long, value_parser = super::shell::parse_shell)]
        shell: crate::shell::ShellKind,
        #[arg(long)]
        index: usize,
        #[arg(last = true, allow_hyphen_values = true)]
        argv: Vec<String>,
    },
    /// Run a frozen pipeline received on the private input channel.
    RunPipeline {
        #[arg(long, value_name = "HEX", value_parser = parse_digest)]
        digest: String,
    },
    /// Drain `<common>/vwt/trash/` under `<common>/vwt/trash.lock`.
    #[command(name = "_drain-trash")]
    DrainTrash {
        /// Path to the repository's canonical `git-common-dir`.
        #[arg(long = "git-common-dir")]
        git_common_dir: PathBuf,
        /// Optional empty placeholder directory to remove after parent shell `cd`.
        #[arg(long = "placeholder")]
        placeholder: Option<PathBuf>,
        /// Wait for an active drainer instead of exiting immediately when locked.
        #[arg(long = "blocking")]
        blocking: bool,
    },
}

fn parse_digest(value: &str) -> Result<String, String> {
    if value.len() == 64 && value.bytes().all(|c| c.is_ascii_hexdigit()) {
        Ok(value.to_ascii_lowercase())
    } else {
        Err("expected a 64-digit hexadecimal SHA-256 digest".into())
    }
}

//! Worktree grammar shares the standalone verbs; JSON and verbosity belong to the outer CLI.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-076#SYS-HARNESS-DELIVERY");

use std::path::PathBuf;

#[derive(Debug, clap::Args)]
pub struct WtArgs {
    /// Git working directory.
    #[arg(short = 'C', long, global = true)]
    pub chdir: Option<PathBuf>,
    /// Override the vwt configuration file.
    #[arg(long, global = true)]
    pub config: Option<PathBuf>,
    /// Approve repository worktree hooks for this invocation.
    #[arg(short = 'y', long, global = true)]
    pub yes: bool,
    #[command(subcommand)]
    pub command: vibe_wt::WtCommand,
}

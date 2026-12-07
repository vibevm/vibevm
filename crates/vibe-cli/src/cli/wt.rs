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
    pub command: WtCommand,
}

#[derive(Debug, clap::Subcommand)]
pub enum WtCommand {
    #[command(flatten)]
    Standalone(vibe_wt::WtCommand),
    /// Launch an agent with this worktree's boot instructions, without installing files.
    Exec(ExecArgs),
}

#[derive(Debug, clap::Args)]
pub struct ExecArgs {
    /// Agent: claude, codex, qwen, opencode, pi, hermes, or gemini.
    pub agent: crate::commands::wt_exec::ExecAgent,
    /// Select a registered worktree by branch or directory.
    #[arg(long)]
    pub worktree: Option<String>,
    /// Show the launch plan without starting the agent.
    #[arg(long)]
    pub dry_run: bool,
    /// Arguments forwarded verbatim after `--`.
    #[arg(last = true)]
    pub args: Vec<String>,
}

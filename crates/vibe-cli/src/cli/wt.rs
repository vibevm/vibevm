//! Share standalone verbs without redeclaring the host-owned display and network flags.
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
    /// Agent: claude, codex, qwen, opencode, pi, hermes, or agy.
    pub agent: crate::commands::wt_exec::ExecAgent,
    /// Select a registered worktree by branch or directory.
    #[arg(long)]
    pub worktree: Option<String>,
    /// Show the launch plan without starting the agent.
    #[arg(long)]
    pub dry_run: bool,
    /// Do not grant the agent access to external linked dependency stores.
    #[arg(long)]
    pub no_store_access: bool,
    /// Enable prefix delivery for this invocation.
    #[arg(long, conflicts_with = "no_prefix")]
    pub use_prefix: bool,
    /// Disable prefix delivery for this invocation.
    #[arg(long, conflicts_with = "use_prefix")]
    pub no_prefix: bool,
    /// Agy carrier: hook or agent.
    #[arg(long, value_parser = crate::commands::agent::prefix_flags::carrier_arg, value_name = "hook|agent")]
    pub agy_carrier: Option<vibe_core::manifest::AgyCarrierMode>,
    /// Arguments forwarded verbatim after `--`.
    #[arg(last = true)]
    pub args: Vec<String>,
}

#[cfg(test)]
#[test]
fn mcp_inventory_worktree_help_has_no_rustdoc_even_on_hidden_leaves() {
    use clap::CommandFactory;
    fn check(mut command: clap::Command) {
        let short = command.render_help().to_string();
        let long = command.render_long_help().to_string();
        for help in [short, long] {
            assert!(
                !help.contains("```") && !help.contains("use clap::Parser"),
                "{help}"
            );
        }
        for child in command.get_subcommands() {
            check(child.clone());
        }
    }
    check(super::Cli::command().find_subcommand("wt").unwrap().clone());
    check(vibe_wt::WtCli::command());
}

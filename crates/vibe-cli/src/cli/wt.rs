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
    #[command(flatten)]
    pub launch: super::files::LaunchArgs,
    #[command(subcommand)]
    pub command: Option<vibe_wt::WtCommand>,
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

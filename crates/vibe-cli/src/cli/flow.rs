specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-088#FLOW-BOOTSTRAP-COMMAND");

use std::path::PathBuf;

/// Commands for installed flows.
#[derive(Debug, clap::Args)]
pub struct FlowArgs {
    #[command(subcommand)]
    pub command: FlowCommand,
}

#[derive(Debug, clap::Subcommand)]
pub enum FlowCommand {
    /// Create a flow's declared starter files without overwriting existing files.
    Bootstrap(BootstrapArgs),
}

#[derive(Debug, clap::Args)]
pub struct BootstrapArgs {
    /// Installed flow coordinate (group/name).
    pub package: String,
    /// Show which files would be created, without writing any files.
    #[arg(long)]
    pub plan_only: bool,
    /// Project to bootstrap.
    #[arg(long, default_value = ".")]
    pub path: PathBuf,
}

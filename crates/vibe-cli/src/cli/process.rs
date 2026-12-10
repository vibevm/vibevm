//! Argument structs for `vibe process`, the status of a change's declared
//! process (PROP-084 ##STATUS-COMMAND). The hub re-exports them, so
//! `crate::cli::ProcessArgs` is the address.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-084#STATUS-COMMAND");

use std::path::PathBuf;

/// `vibe process` — the declared process of a change (PROP-084).
#[derive(Debug, clap::Args)]
pub struct ProcessArgs {
    #[command(subcommand)]
    pub command: ProcessSubcommand,
}

/// The verbs of `vibe process`.
#[derive(Debug, clap::Subcommand)]
pub enum ProcessSubcommand {
    /// Which artifacts of one change exist, which can be written now and
    /// which wait for another. Read-only: no write, no network.
    Status(ProcessStatusArgs),
}

/// Arguments of `vibe process status`.
#[derive(Debug, clap::Args)]
pub struct ProcessStatusArgs {
    #[command(flatten)]
    pub target_pair: crate::cli::TargetPairArgs,
    /// The change: its id, `native:<id>` or `<mount>:<name>`.
    #[arg(long, value_name = "ID")]
    pub change: String,

    /// Include the gates array even when the process declares no gates.
    #[arg(long)]
    pub with_gates: bool,

    /// Project root; defaults to the current directory.
    #[arg(long, default_value = ".")]
    pub path: PathBuf,
}

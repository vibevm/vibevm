//! Worktree trash maintenance grammar.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

/// Select a trash operation.
///
/// ```
/// use clap::Parser;
/// use vibe_wt::cli::WtCli;
/// assert!(WtCli::try_parse_from(["vwt", "trash", "status"]).is_ok());
/// ```
#[derive(Debug, Clone, clap::Args)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct TrashArgs {
    /// Operation to perform.
    #[command(subcommand)]
    pub action: TrashSubcommand,
}

/// Operations available under `trash`.
///
/// ```
/// use clap::Parser;
/// use vibe_wt::cli::WtCli;
/// assert!(WtCli::try_parse_from(["vwt", "trash", "status"]).is_ok());
/// ```
#[derive(Debug, Clone, clap::Subcommand)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub enum TrashSubcommand {
    /// Inspect the trash ledger.
    Status,
    /// Drain staged trash.
    Empty {
        /// Wait for the reaper.
        #[arg(long)]
        wait: bool,
        /// Preview changes without modifying anything.
        #[arg(long)]
        dry_run: bool,
    },
}

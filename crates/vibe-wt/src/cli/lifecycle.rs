#![deny(unsafe_code)]
use clap::{Args, Subcommand};
/// ```
/// let _:Option<vibe_wt::cli::SleepArgs>=None;
/// ```
#[derive(Debug, Clone, Args)]
#[command(long_about=None)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct SleepArgs {
    pub target: Option<String>,
    #[arg(long)]
    pub dry_run: bool,
}
/// ```
/// let _:Option<vibe_wt::cli::WakeArgs>=None;
/// ```
#[derive(Debug, Clone, Args)]
#[command(long_about=None)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct WakeArgs {
    pub target: Option<String>,
}
/// ```
/// let _:Option<vibe_wt::cli::ResourcesArgs>=None;
/// ```
#[derive(Debug, Clone, Args)]
#[command(long_about=None)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct ResourcesArgs {
    #[command(subcommand)]
    pub action: ResourcesSubcommand,
}
/// ```
/// let _:Option<vibe_wt::cli::ResourcesSubcommand>=None;
/// ```
#[derive(Debug, Clone, Subcommand)]
#[command(long_about=None)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub enum ResourcesSubcommand {
    /// Recreate the selected place's resources for its current branch.
    Recreate {
        target: Option<String>,
        #[arg(long)]
        dry_run: bool,
    },
    /// Show declarations and unreleased resources (pass -v/--verbose for raw commands and IDs).
    Status { target: Option<String> },
    /// Retry release by record ID or slot.
    Down { selector: String },
}

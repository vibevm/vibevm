//! Atomic worktree step grammar.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

/// Select a step operation.
///
/// ```
/// use clap::Parser;
/// use vibe_wt::cli::WtCli;
/// assert!(WtCli::try_parse_from(["vwt", "step", "diff"]).is_ok());
/// ```
#[derive(Debug, Clone, clap::Args)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct StepArgs {
    /// Operation to perform.
    #[command(subcommand)]
    pub action: StepSubcommand,
}

/// Operations available under `step`.
///
/// ```
/// use clap::Parser;
/// use vibe_wt::cli::WtCli;
/// assert!(WtCli::try_parse_from(["vwt", "step", "diff"]).is_ok());
/// ```
#[derive(Debug, Clone, clap::Subcommand)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub enum StepSubcommand {
    /// Inspect changes against a base.
    Diff {
        /// Optional target branch or worktree.
        target: Option<String>,
        /// Override the comparison base.
        #[arg(long)]
        base: Option<String>,
        /// Show a diffstat.
        #[arg(long)]
        stat: bool,
        /// Show changed file names.
        #[arg(long)]
        files: bool,
        /// Include uncommitted changes.
        #[arg(long, conflicts_with = "committed")]
        working_tree: bool,
        /// Compare committed changes only.
        #[arg(long)]
        committed: bool,
        /// Preview changes without modifying anything.
        #[arg(long)]
        dry_run: bool,
    },
    /// Rebase onto a target.
    Rebase {
        /// Optional target branch or worktree.
        target: Option<String>,
        /// Preview changes without modifying anything.
        #[arg(long)]
        dry_run: bool,
    },
    /// Combine commits into one.
    Squash {
        /// Optional target branch or worktree.
        target: Option<String>,
        /// Keep the existing message.
        #[arg(long, conflicts_with_all = ["edit", "message"])]
        keep_message: bool,
        /// Supply the new message.
        #[arg(short = 'm', long, conflicts_with = "edit")]
        message: Option<String>,
        /// Edit the commit message interactively.
        #[arg(long)]
        edit: bool,
        /// Preview changes without modifying anything.
        #[arg(long)]
        dry_run: bool,
    },
    /// Advance a branch locally or publish to a named remote.
    Push(PushArgs),
    /// Publish a branch to a remote.
    Publish(PushArgs),
    /// Exchange branches between worktrees. Resume an interrupted exchange by worktree path.
    Promote {
        /// Branch to promote.
        branch: Option<String>,
        /// Preview changes without modifying anything.
        #[arg(long)]
        dry_run: bool,
        /// Inspect all users instead of just this user on Linux.
        #[arg(long)]
        strict_locks: bool,
        /// Wait for holders up to this duration.
        #[arg(long)]
        wait: Option<String>,
    },
    /// Move a linked worktree.
    Relocate {
        /// Worktree to relocate.
        worktree: Option<String>,
        /// New location.
        #[arg(long, conflicts_with = "reapply_template")]
        to: Option<std::path::PathBuf>,
        /// Recompute the location from the configured template.
        #[arg(long)]
        reapply_template: bool,
        /// Preview changes without modifying anything.
        #[arg(long)]
        dry_run: bool,
        /// Inspect all users instead of just this user on Linux.
        #[arg(long)]
        strict_locks: bool,
        /// Wait for holders up to this duration.
        #[arg(long)]
        wait: Option<String>,
        /// Request relocation even if ordinary checks warn.
        #[arg(long, hide = true)]
        force: bool,
        /// Attest that the external owner released this unmanaged checkout.
        #[arg(long)]
        ownership_released: bool,
    },
}

/// Guarded local advance or remote publication.
///
/// ```
/// use clap::Parser;
/// use vibe_wt::cli::WtCli;
/// assert!(WtCli::try_parse_from(["vwt", "step", "push", "topic", "--dry-run"]).is_ok());
/// ```
#[derive(Debug, Clone, clap::Args)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct PushArgs {
    /// Optional target branch or worktree.
    pub target: Option<String>,
    /// Name of the remote to publish to.
    #[arg(long)]
    pub remote: Option<String>,
    /// Destination branch.
    #[arg(long)]
    pub to: Option<String>,
    /// Guard only the remote destination ref with a lease; local refs are not protected.
    #[arg(long)]
    pub force_with_lease: bool,
    /// Expected remote object ID (empty means the ref must be absent).
    #[arg(long)]
    pub expected_oid: Option<String>,
    /// Allow publishing from a dirty working tree.
    #[arg(long)]
    pub allow_dirty: bool,
    /// Preview changes without modifying anything.
    #[arg(long)]
    pub dry_run: bool,
}

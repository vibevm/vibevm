specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
);
use clap::{Args, Subcommand};
use std::path::PathBuf;
/// Arguments for `vwt approvals`.
///
/// ```
/// use clap::Parser;
/// use vibe_wt::cli::WtCli;
///
/// let cli = WtCli::try_parse_from(["vwt", "approvals", "list"]).unwrap();
/// assert!(!cli.json);
/// ```
#[derive(Debug, Clone, Args)]
#[command(long_about = None)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct ApprovalsArgs {
    /// Approvals operation (`list`, `add`, or `clear`).
    #[command(subcommand)]
    pub action: ApprovalsSubcommand,
}

/// Subcommands of `vwt approvals`.
///
/// ```
/// use clap::Parser;
/// use vibe_wt::cli::WtCli;
///
/// let cli = WtCli::try_parse_from(["vwt", "approvals", "clear", "--all"]).unwrap();
/// assert!(!cli.yes);
/// ```
#[derive(Debug, Clone, Subcommand)]
#[command(long_about = None)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub enum ApprovalsSubcommand {
    /// List approved hook templates.
    List {
        /// Show approvals across all repositories.
        #[arg(long = "all")]
        all: bool,
    },
    /// Approve explicit command templates (or all hooks from `.vwt.toml` if omitted).
    Add {
        /// Raw command templates to approve for the current repository.
        commands: Vec<String>,
    },
    /// Clear approvals for the current repository (or all repositories with `--all`).
    Clear {
        /// Clear approvals across all repositories.
        #[arg(long = "all")]
        all: bool,
    },
}
/// Show changes against a base.
/// ```
/// use vibe_wt::cli::DiffArgs;
/// assert!(<DiffArgs as clap::Args>::group_id().is_some());
/// ```
#[derive(Debug, Clone, Args)]
#[command(long_about = None)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct DiffArgs {
    /// Branch or revision.
    pub target: Option<String>,
    /// Base.
    #[arg(long)]
    pub base: Option<String>,
    /// Stat.
    #[arg(long, conflicts_with = "files")]
    pub stat: bool,
    /// Files.
    #[arg(long)]
    pub files: bool,
    /// Working tree.
    #[arg(long, conflicts_with = "committed")]
    pub working_tree: bool,
    /// Committed.
    #[arg(long)]
    pub committed: bool,
    /// Preview without making changes.
    #[arg(long)]
    pub dry_run: bool,
}

/// Combine commits into one.
/// ```
/// use vibe_wt::cli::SquashArgs;
/// assert!(<SquashArgs as clap::Args>::group_id().is_some());
/// ```
#[derive(Debug, Clone, Args)]
#[command(long_about = None)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct SquashArgs {
    /// Combine a contiguous range instead of squashing the branch.
    #[arg(long = "commits", value_name = "OID", num_args = 2.., conflicts_with_all = ["target", "edit", "keep_message"])]
    pub commits: Vec<String>,
    /// Permit rewriting published commits.
    #[arg(long, requires = "commits")]
    pub allow_pushed: bool,
    /// Branch or revision.
    pub target: Option<String>,
    /// Keep message.
    #[arg(long, conflicts_with_all = ["edit", "message"])]
    pub keep_message: bool,
    /// Message.
    #[arg(short = 'm', long, conflicts_with = "edit")]
    pub message: Option<String>,
    /// Edit.
    #[arg(long)]
    pub edit: bool,
    /// Preview without making changes.
    #[arg(long)]
    pub dry_run: bool,
}

/// Replay commits on a new base.
/// ```
/// use vibe_wt::cli::RebaseArgs;
/// assert!(<RebaseArgs as clap::Args>::group_id().is_some());
/// ```
#[derive(Debug, Clone, Args)]
#[command(long_about = None)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct RebaseArgs {
    /// Replay an explicit plan onto the target.
    #[arg(short = 'i', long, conflicts_with_all = ["continue", "abort", "recover"])]
    pub interactive: bool,
    /// Ordered action:oid[:message] (repeat for each step).
    #[arg(long, requires = "interactive")]
    pub step: Vec<String>,
    /// Permit rewriting published commits.
    #[arg(long, requires = "interactive")]
    pub allow_pushed: bool,
    /// Resume after resolving conflicts or editing.
    #[arg(long, conflicts_with_all = ["interactive", "target", "abort", "recover", "dry_run"])]
    pub r#continue: bool,
    /// Restore the original checkout.
    #[arg(long, conflicts_with_all = ["interactive", "target", "continue", "recover", "dry_run"])]
    pub abort: bool,
    /// Resume an interrupted session.
    #[arg(long, conflicts_with_all = ["interactive", "target", "continue", "abort", "dry_run"])]
    pub recover: bool,
    /// Branch or revision.
    pub target: Option<String>,
    /// Preview without making changes.
    #[arg(long)]
    pub dry_run: bool,
}

/// Fast-forward the target local branch like merge, without hooks or worktree cleanup.
/// ```
/// use vibe_wt::cli::AdvanceArgs;
/// assert!(<AdvanceArgs as clap::Args>::group_id().is_some());
/// ```
#[derive(Debug, Clone, Args)]
#[command(long_about = None)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct AdvanceArgs {
    /// Branch or revision.
    pub target: Option<String>,
    /// Target branch.
    #[arg(long = "target", conflicts_with = "target", value_name = "BRANCH")]
    pub named_target: Option<String>,
    /// Preview without making changes.
    #[arg(long)]
    pub dry_run: bool,
}

/// Push a worktree branch to a remote.
/// ```
/// use vibe_wt::cli::PublishArgs;
/// assert!(<PublishArgs as clap::Args>::group_id().is_some());
/// ```
#[derive(Debug, Clone, Args)]
#[command(long_about = None)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct PublishArgs {
    /// Branch or revision.
    pub target: Option<String>,
    /// Remote.
    #[arg(long)]
    pub remote: Option<String>,
    /// To.
    #[arg(long)]
    pub to: Option<String>,
    /// Force with lease.
    #[arg(long)]
    pub force_with_lease: bool,
    /// Expected remote object ID (empty means the ref must be absent).
    #[arg(long)]
    pub expected_oid: Option<String>,
    /// Allow dirty.
    #[arg(long)]
    pub allow_dirty: bool,
    /// Preview without making changes.
    #[arg(long)]
    pub dry_run: bool,
}

/// Exchange the primary and linked worktrees.
/// ```
/// use vibe_wt::cli::SwapArgs;
/// assert!(<SwapArgs as clap::Args>::group_id().is_some());
/// ```
#[derive(Debug, Clone, Args)]
#[command(long_about = None)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct SwapArgs {
    /// Branch or revision.
    pub target: Option<String>,
    /// Preview without making changes.
    #[arg(long)]
    pub dry_run: bool,
    /// Strict locks.
    #[arg(long)]
    pub strict_locks: bool,
    /// Wait for open file holders.
    #[arg(long = "wait-holders", alias = "wait", value_name = "DURATION")]
    pub wait_holders: Option<String>,
}

/// Relocate a linked worktree folder on disk.
/// ```
/// use vibe_wt::cli::RelocateArgs;
/// assert!(<RelocateArgs as clap::Args>::group_id().is_some());
/// ```
#[derive(Debug, Clone, Args)]
#[command(long_about = None)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct RelocateArgs {
    /// Worktree.
    pub worktree: Option<String>,
    /// To.
    #[arg(long, conflicts_with = "reapply_template")]
    pub to: Option<PathBuf>,
    /// Reapply template.
    #[arg(long)]
    pub reapply_template: bool,
    /// Preview without making changes.
    #[arg(long)]
    pub dry_run: bool,
    /// Strict locks.
    #[arg(long)]
    pub strict_locks: bool,
    /// Wait for open file holders.
    #[arg(long = "wait-holders", alias = "wait", value_name = "DURATION")]
    pub wait_holders: Option<String>,
    /// Confirm that external ownership has been released.
    #[arg(long)]
    pub ownership_released: bool,
}

/// ```
/// use vibe_wt::cli::StatusArgs;
/// ```
#[derive(Debug, Clone, Args)]
#[command(long_about=None)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct StatusArgs {
    /// Set the selected checkout lifetime.
    #[arg(long)]
    pub until: Option<String>,
    pub target: Option<String>,
}

/// ```
/// use vibe_wt::cli::UndoArgs;
/// ```
#[derive(Debug, Clone, Args)]
#[command(long_about=None)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct UndoArgs {
    #[arg(value_name = "N|#N|OP_ID")]
    pub id: Option<String>,
    #[arg(long, conflicts_with = "id")]
    pub list: bool,
    #[arg(long = "dry-run")]
    pub dry_run: bool,
}

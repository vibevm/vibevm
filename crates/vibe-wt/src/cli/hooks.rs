//! Hook run inspection and execution options.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

/// Select a hooks operation.
///
/// ```
/// use clap::Parser;
/// use vibe_wt::cli::WtCli;
/// assert!(WtCli::try_parse_from(["vwt", "hooks", "status"]).is_ok());
/// ```
#[derive(Debug, Clone, clap::Args)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct HooksArgs {
    /// Operation to perform.
    #[command(subcommand)]
    pub action: HooksSubcommand,
}

/// Operations available under `hooks`.
///
/// ```
/// use clap::Parser;
/// use vibe_wt::cli::WtCli;
/// assert!(WtCli::try_parse_from(["vwt", "hooks", "status"]).is_ok());
/// ```
#[derive(Debug, Clone, clap::Subcommand)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub enum HooksSubcommand {
    /// Inspect one run or the latest runs.
    Status {
        /// Optional run identifier.
        run_id: Option<String>,
        /// Wait for the run to finish.
        #[arg(long)]
        wait: bool,
    },
    /// Read captured hook output.
    Logs {
        /// Run identifier (defaults to the current worktree).
        run_id: Option<String>,
        /// Continue reading as output arrives.
        #[arg(long)]
        follow: bool,
    },
    /// Request cancellation of a specific run.
    Cancel {
        /// Run identifier (defaults to the current worktree).
        run_id: Option<String>,
    },
}

/// Execution mode for lifecycle hooks.
///
/// ```
/// use clap::Parser;
/// use vibe_wt::cli::WtCli;
/// assert!(WtCli::try_parse_from(["vwt", "switch", "topic", "--foreground"]).is_ok());
/// ```
#[derive(Debug, Clone, clap::Args)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct HookRunArgs {
    /// Run hooks in the foreground.
    #[arg(long, conflicts_with = "background")]
    pub foreground: bool,
    /// Detach eligible post hooks.
    #[arg(long)]
    pub background: bool,
    /// Wait for detached hooks to finish.
    #[arg(long)]
    pub wait: bool,
}

impl HookRunArgs {
    /// Whether non-default hook scheduling was requested.
    ///
    /// ```
    /// use clap::Parser;
    /// use vibe_wt::{WtCli,WtCommand};
    /// let args = WtCli::try_parse_from(["vwt", "init", "--wait"])?;
    /// assert!(matches!(args.command, WtCommand::Init(cmd) if cmd.hooks.requested()));
    /// # Ok::<(), clap::Error>(())
    /// ```
    pub fn requested(&self) -> bool {
        self.wait || self.foreground || self.background
    }
}

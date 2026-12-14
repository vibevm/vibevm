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
#[command(long_about = None)]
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
#[command(long_about = None)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub enum HooksSubcommand {
    /// Inspect one run or the latest runs.
    Status {
        /// Optional run identifier.
        run_id: Option<String>,
        /// Wait for the run to finish.
        #[arg(long, alias = "wait-hooks")]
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
    /// List approved commands.
    Approved {
        #[arg(long)]
        all: bool,
    },
    /// Approve selected or configured commands.
    Approve { commands: Vec<String> },
    /// Remove approvals.
    Revoke {
        #[arg(conflicts_with = "all")]
        commands: Vec<String>,
        #[arg(long)]
        all: bool,
    },
}
/// Choose how lifecycle hooks run.
/// ```
/// use vibe_wt::cli::HookMode;
/// assert_ne!(HookMode::Background, HookMode::Wait);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub enum HookMode {
    Foreground,
    Background,
    Wait,
}

/// Execution mode for lifecycle hooks.
///
/// ```
/// use clap::Parser;
/// use vibe_wt::cli::WtCli;
/// assert!(WtCli::try_parse_from(["vwt", "switch", "topic", "--foreground"]).is_ok());
/// ```
#[derive(Debug, Clone, clap::Args)]
#[command(long_about = None)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct HookRunArgs {
    /// Schedule lifecycle hooks.
    #[arg(long="hooks",value_name="MODE",conflicts_with_all=["foreground","background","wait_hooks","wait"])]
    pub mode: Option<HookMode>,
    /// Wait for background hooks to finish.
    #[arg(long, conflicts_with = "foreground")]
    pub wait_hooks: bool,
    #[arg(long, hide = true, conflicts_with = "background")]
    pub foreground: bool,
    /// Detach eligible post hooks.
    #[arg(long, conflicts_with = "foreground")]
    pub background: bool,
    /// Wait for detached hooks to finish.
    #[arg(long, hide = true, conflicts_with = "foreground")]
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
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
    )]
    pub fn requested(&self) -> bool {
        self.is_foreground() || self.schedule().is_some()
    }
    /// Whether foreground execution was explicitly requested.
    /// ```
    /// use vibe_wt::cli::HookRunArgs;
    /// let check:fn(&HookRunArgs)->bool=HookRunArgs::is_foreground;
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
    )]
    pub fn is_foreground(&self) -> bool {
        self.foreground || self.mode == Some(HookMode::Foreground)
    }
    /// Background scheduling, with true indicating a blocking wait.
    /// ```
    /// use vibe_wt::cli::HookRunArgs;
    /// let schedule:fn(&HookRunArgs)->Option<bool>=HookRunArgs::schedule;
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
    )]
    pub fn schedule(&self) -> Option<bool> {
        let wait = self.wait || self.wait_hooks || self.mode == Some(HookMode::Wait);
        (wait || self.background || self.mode == Some(HookMode::Background)).then_some(wait)
    }
}

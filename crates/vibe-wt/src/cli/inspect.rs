//! List, template and statusline argument types.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

/// Sort order for worktree rows.
///
/// ```
/// use clap::Parser;
/// use vibe_wt::cli::WtCli;
/// assert!(WtCli::try_parse_from(["vwt", "list", "--sort", "recent"]).is_ok());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub enum ListSort {
    Branch,
    Recent,
    Size,
    Dirty,
}

/// Interpretation of the rendered template.
///
/// ```
/// use clap::Parser;
/// use vibe_wt::cli::WtCli;
/// assert!(WtCli::try_parse_from(["vwt", "eval", "text", "--context", "text"]).is_ok());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub enum EvalContext {
    Path,
    Hook,
    Text,
}

/// Output format of a cached status snapshot.
///
/// ```
/// use clap::Parser;
/// use vibe_wt::cli::WtCli;
/// assert!(WtCli::try_parse_from(["vwt", "statusline", "--format", "tmux"]).is_ok());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub enum StatuslineFormat {
    Ansi,
    Plain,
    Json,
    Tmux,
}

/// Render a template with an explicit context.
///
/// ```
/// use clap::Parser;
/// use vibe_wt::cli::WtCli;
/// assert!(WtCli::try_parse_from(["vwt", "eval", "{branch}"]).is_ok());
/// ```
#[derive(Debug, Clone, clap::Args)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct EvalArgs {
    /// Template source.
    pub template: String,
    /// Override the branch.
    #[arg(long)]
    pub branch: Option<String>,
    /// Override the slot.
    #[arg(long)]
    pub slot: Option<u32>,
    /// Select the template context.
    #[arg(long, value_enum, default_value = "text")]
    pub context: EvalContext,
}

/// Read a cached statusline snapshot.
///
/// ```
/// use clap::Parser;
/// use vibe_wt::cli::WtCli;
/// assert!(WtCli::try_parse_from(["vwt", "statusline"]).is_ok());
/// ```
#[derive(Debug, Clone, clap::Args)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct StatuslineArgs {
    /// Select the output format.
    #[arg(long, value_enum, default_value = "ansi")]
    pub format: StatuslineFormat,
}

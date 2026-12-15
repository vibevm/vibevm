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

use clap::Args;
/// Arguments for `vwt df`.
///
/// ```
/// use clap::Parser;
/// use vibe_wt::cli::WtCli;
///
/// let cli = WtCli::try_parse_from(["vwt", "df", "--all", "--json"]).unwrap();
/// assert!(cli.json);
/// ```
#[derive(Debug, Clone, Args)]
#[command(long_about = None)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct DfArgs {
    /// Aggregate disk usage across all registered repositories.
    #[arg(long = "all")]
    pub all: bool,
}

/// Arguments for `vwt for-each`.
///
/// ```
/// use clap::Parser;
/// use vibe_wt::cli::WtCli;
///
/// let cli = WtCli::try_parse_from(["vwt", "for-each", "--", "echo", "hi"]).unwrap();
/// assert!(!cli.json);
/// ```
#[derive(Debug, Clone, Args)]
#[command(long_about = None)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct ForEachArgs {
    /// Capture bounded output for each worktree.
    #[arg(long)]
    pub capture_output: bool,
    /// Direct argv executed inside each live worktree (JSON context written on stdin).
    #[arg(last = true, required = true)]
    pub argv: Vec<String>,
}

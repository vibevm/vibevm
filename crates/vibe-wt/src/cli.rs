//! Command-line grammar (`WtCli`) and dispatch entrypoint (`run_from_args`) for
//! both the standalone `vwt` binary and `vibe wt` embedding.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

mod dispatch;

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};
use vibe_reflink::LinkMode;

use crate::shell::ShellKind;

pub use dispatch::run_from_args;

/// Type alias matching external callers expecting `Cli`.
pub type Cli = WtCli;

/// CLI linking strategy flag mapping onto [`vibe_reflink::LinkMode`].
///
/// ```
/// use vibe_reflink::LinkMode;
/// use vibe_wt::cli::CliLinkMode;
///
/// assert_eq!(LinkMode::from(CliLinkMode::Reflink), LinkMode::Reflink);
/// assert_eq!(LinkMode::from(CliLinkMode::Symlink), LinkMode::Symlink);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub enum CliLinkMode {
    /// Automatic filesystem-aware linking (`reflink` -> `copy`).
    Auto,
    /// Strict copy-on-write reflink only.
    Reflink,
    /// Hardlink files when on the same filesystem.
    Hardlink,
    /// Full byte-for-byte copy.
    Copy,
    /// Symbolic link (or unprivileged NTFS directory junction on Windows).
    Symlink,
}

impl From<CliLinkMode> for LinkMode {
    fn from(value: CliLinkMode) -> Self {
        match value {
            CliLinkMode::Auto => Self::Auto,
            CliLinkMode::Reflink => Self::Reflink,
            CliLinkMode::Hardlink => Self::Hardlink,
            CliLinkMode::Copy => Self::Copy,
            CliLinkMode::Symlink => Self::Symlink,
        }
    }
}

/// Top-level `vwt` / `vibe wt` CLI arguments.
///
/// ```
/// use clap::Parser;
/// use vibe_wt::cli::WtCli;
///
/// let cli = WtCli::try_parse_from(["vwt", "list", "--json"]).unwrap();
/// assert!(cli.json);
/// ```
#[derive(Debug, Clone, Parser)]
#[command(
    name = "vwt",
    about = "Worktree manager with 5-mode linking, deterministic slots, and safe git plumbing"
)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct WtCli {
    /// Run as if `vwt` was started in `<DIR>` instead of the current directory.
    #[arg(short = 'C', long = "chdir", global = true)]
    pub chdir: Option<PathBuf>,

    /// Explicit user config file override.
    #[arg(long = "config", global = true)]
    pub config: Option<PathBuf>,

    /// Ephemeral one-shot approval for unapproved repository hooks (never writes `approvals.toml`).
    #[arg(short = 'y', long = "yes", global = true)]
    pub yes: bool,

    /// Emit structured JSON on stdout.
    #[arg(long = "json", global = true)]
    pub json: bool,

    /// Enable verbose diagnostics on stderr.
    #[arg(short = 'v', long = "verbose", global = true)]
    pub verbose: bool,

    /// Selected subcommand.
    #[command(subcommand)]
    pub command: WtCommand,
}

/// Subcommands supported by `vwt` and `vibe wt`.
///
/// ```
/// use clap::Parser;
/// use vibe_wt::cli::{WtCli, WtCommand};
///
/// let cli = WtCli::try_parse_from(["vwt", "shell-init", "bash"]).unwrap();
/// assert!(matches!(cli.command, WtCommand::ShellInit(_)));
/// ```
#[derive(Debug, Clone, Subcommand)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub enum WtCommand {
    /// Initialize and hydrate the current worktree (Orca / `git worktree add` ready).
    Init(InitArgs),
    /// Switch to an existing worktree or create a new branch worktree (`^`, `@`, `-`).
    Switch(SwitchArgs),
    /// List worktrees with slot, dirty, ahead/behind, and 6-tier integration status.
    List(ListArgs),
    /// Safely remove a worktree after enforcing all 6 unconditional safety gates.
    Remove(RemoveArgs),
    /// Prune integrated worktrees older than `--min-age` and reclaim orphaned slots.
    Prune(PruneArgs),
    /// Safely merge the current worktree branch into its local target branch via CAS.
    Merge(MergeArgs),
    /// Report apparent vs physical CoW disk usage across worktrees.
    Df(DfArgs),
    /// Emit a hardened shell wrapper (`bash`, `zsh`, `fish`, `pwsh`).
    ShellInit(ShellInitArgs),
    /// Execute a command directly across every live worktree with JSON context on stdin.
    ForEach(ForEachArgs),
    /// Inspect, add, or clear machine-local hook approvals in `approvals.toml`.
    Approvals(ApprovalsArgs),
    /// Hidden internal maintenance subcommands.
    #[command(hide = true)]
    Internal(InternalArgs),
}

/// Arguments for `vwt init`.
///
/// ```
/// use clap::Parser;
/// use vibe_wt::cli::WtCli;
///
/// let cli = WtCli::try_parse_from(["vwt", "init", "--dry-run"]).unwrap();
/// assert!(!cli.yes);
/// ```
#[derive(Debug, Clone, Args)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct InitArgs {
    /// Override default linking strategy for hydration.
    #[arg(long = "link-mode", value_enum)]
    pub link_mode: Option<CliLinkMode>,
    /// Explicit source worktree directory to hydrate from.
    #[arg(long = "from")]
    pub from: Option<PathBuf>,
    /// Preview slot allocation and hydration entries without modifying disk.
    #[arg(long = "dry-run")]
    pub dry_run: bool,
}

/// Arguments for `vwt switch`.
///
/// ```
/// use clap::Parser;
/// use vibe_wt::cli::WtCli;
///
/// let cli = WtCli::try_parse_from(["vwt", "switch", "-c", "feat/x", "--base", "main"]).unwrap();
/// assert!(!cli.json);
/// ```
#[derive(Debug, Clone, Args)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct SwitchArgs {
    /// Branch name, worktree path, or shorthand (`^`, `@`, `-`).
    pub target: String,
    /// Create a new branch and worktree.
    #[arg(short = 'c', long = "create")]
    pub create: bool,
    /// Base git ref for `--create`.
    #[arg(long = "base")]
    pub base: Option<String>,
    /// Explicit destination worktree path.
    #[arg(long = "path")]
    pub path: Option<PathBuf>,
    /// Atomically move a blocking non-worktree path to `<path>.bak.<timestamp>`.
    #[arg(long = "clobber")]
    pub clobber: bool,
    /// Override default linking strategy for hydration.
    #[arg(long = "link-mode", value_enum)]
    pub link_mode: Option<CliLinkMode>,
    /// Skip automatic slot allocation and hydration after creating a worktree.
    #[arg(long = "no-init")]
    pub no_init: bool,
    /// Direct command to execute inside the target worktree (pass extra args after `--`).
    #[arg(short = 'x', long = "execute")]
    pub execute: Option<String>,
    /// Do not write `VWT_DIRECTIVE_CD_FILE`.
    #[arg(long = "no-cd")]
    pub no_cd: bool,
    /// Arguments passed to `-x`/`--execute` after `--`.
    #[arg(last = true)]
    pub execute_args: Vec<String>,
}

/// Arguments for `vwt list`.
///
/// ```
/// use clap::Parser;
/// use vibe_wt::cli::WtCli;
///
/// let cli = WtCli::try_parse_from(["vwt", "list", "--all"]).unwrap();
/// assert!(!cli.yes);
/// ```
#[derive(Debug, Clone, Args)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct ListArgs {
    /// Aggregate worktrees across all repositories registered in `repos.toml`.
    #[arg(long = "all")]
    pub all: bool,
}

/// Arguments for `vwt remove`.
///
/// ```
/// use clap::Parser;
/// use vibe_wt::cli::WtCli;
///
/// let cli = WtCli::try_parse_from(["vwt", "remove", "feat", "--force", "--foreground"]).unwrap();
/// assert!(!cli.json);
/// ```
#[derive(Debug, Clone, Args)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct RemoveArgs {
    /// Target branch name, worktree path, or `@` (defaults to current worktree).
    pub target: Option<String>,
    /// Allow removing a dirty worktree after recording `refs/vwt-backup/<branch>`.
    #[arg(short = 'f', long = "force")]
    pub force: bool,
    /// Allow deleting unmerged branches or the default branch (`-D`/`--force-delete`).
    #[arg(short = 'D', long = "force-delete")]
    pub force_delete: bool,
    /// Retain the local git branch after removing the worktree.
    #[arg(long = "keep-branch")]
    pub keep_branch: bool,
    /// Drain trash synchronously in the foreground.
    #[arg(long = "foreground")]
    pub foreground: bool,
    /// Do not emit `VWT_DIRECTIVE_CD_FILE`.
    #[arg(long = "no-cd")]
    pub no_cd: bool,
}

/// Arguments for `vwt prune`.
///
/// ```
/// use clap::Parser;
/// use vibe_wt::cli::WtCli;
///
/// let cli = WtCli::try_parse_from(["vwt", "prune", "--min-age", "0s", "--dry-run"]).unwrap();
/// assert!(!cli.json);
/// ```
#[derive(Debug, Clone, Args)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct PruneArgs {
    /// Preview integrated worktrees without deleting them.
    #[arg(long = "dry-run")]
    pub dry_run: bool,
    /// Minimum age before pruning (`0s`, `30m`, `2h`, `1d`, or seconds; default `1d`).
    #[arg(long = "min-age", default_value = "1d")]
    pub min_age: String,
    /// Drain staged trash synchronously in the foreground.
    #[arg(long = "foreground")]
    pub foreground: bool,
}

/// Arguments for `vwt merge`.
///
/// ```
/// use clap::Parser;
/// use vibe_wt::cli::WtCli;
///
/// let cli = WtCli::try_parse_from(["vwt", "merge", "--rebase", "--keep"]).unwrap();
/// assert!(!cli.json);
/// ```
#[derive(Debug, Clone, Args)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct MergeArgs {
    /// Target branch name (defaults to repository default branch).
    pub target: Option<String>,
    /// Rebase onto target (`--no-update-refs`) before advancing.
    #[arg(long = "rebase")]
    pub rebase: bool,
    /// Squash branch changes into one commit after recording `refs/vwt-backup/<branch>`.
    #[arg(long = "squash")]
    pub squash: bool,
    /// Commit message used with `--squash`.
    #[arg(short = 'm', long = "message")]
    pub message: Option<String>,
    /// Preserve the source worktree after merging.
    #[arg(long = "keep", alias = "no-remove")]
    pub keep: bool,
    /// Drain trash synchronously when removing the merged worktree.
    #[arg(long = "foreground")]
    pub foreground: bool,
}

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
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct DfArgs {
    /// Aggregate disk usage across all registered repositories.
    #[arg(long = "all")]
    pub all: bool,
}

/// Arguments for `vwt shell-init`.
///
/// ```
/// use clap::Parser;
/// use vibe_wt::cli::WtCli;
///
/// let cli = WtCli::try_parse_from(["vwt", "shell-init", "pwsh", "--cmd", "vwt"]).unwrap();
/// assert!(!cli.json);
/// ```
#[derive(Debug, Clone, Args)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct ShellInitArgs {
    /// Target shell (`bash`, `zsh`, `fish`, or `pwsh`).
    #[arg(value_enum)]
    pub shell: ShellKind,
    /// Command wrapper function name (default: `vwt`).
    #[arg(long = "cmd", default_value = "vwt")]
    pub cmd: String,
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
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct ForEachArgs {
    /// Direct argv executed inside each live worktree (JSON context written on stdin).
    #[arg(last = true, required = true)]
    pub argv: Vec<String>,
}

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

/// Arguments for hidden `vwt internal` maintenance commands.
///
/// ```
/// use clap::Parser;
/// use vibe_wt::cli::WtCli;
///
/// let cli = WtCli::try_parse_from(["vwt", "internal", "_drain-trash", "--git-common-dir", "/tmp/.git"]).unwrap();
/// assert!(!cli.json);
/// ```
#[derive(Debug, Clone, Args)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct InternalArgs {
    /// Hidden internal action.
    #[command(subcommand)]
    pub action: InternalSubcommand,
}

/// Hidden internal subcommands.
///
/// ```
/// use vibe_wt::cli::InternalSubcommand;
///
/// let _ = std::any::type_name::<InternalSubcommand>();
/// ```
#[derive(Debug, Clone, Subcommand)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub enum InternalSubcommand {
    /// Drain `<common>/vwt/trash/` under `<common>/vwt/trash.lock`.
    #[command(name = "_drain-trash")]
    DrainTrash {
        /// Path to the repository's canonical `git-common-dir`.
        #[arg(long = "git-common-dir")]
        git_common_dir: PathBuf,
        /// Optional empty placeholder directory to remove after parent shell `cd`.
        #[arg(long = "placeholder")]
        placeholder: Option<PathBuf>,
        /// Wait for an active drainer instead of exiting immediately when locked.
        #[arg(long = "blocking")]
        blocking: bool,
    },
}

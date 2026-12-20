#![deny(unsafe_code)]
//! Command-line grammar (`WtCli`) and dispatch entrypoint (`run_from_args`) for
//! both the standalone `vwt` binary and `vibe wt` embedding.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

pub mod agent_forward;
mod dispatch;

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};
use vibe_reflink::LinkMode;

mod branch;
mod changelist;
pub use changelist::{ChangelistArgs, ChangelistSubcommand};
mod log_tag;
mod shelf_conflicts;
pub use log_tag::{LogArgs, TagArgs, TagSubcommand, format_log_line};
pub use shelf_conflicts::{ConflictsArgs, ConflictsSubcommand, ShelfArgs, ShelfSubcommand};
mod commit_rollback;
pub use commit_rollback::{CommitArgs, RollbackArgs};
mod subtree;
pub use subtree::{CliSubtreeBy, CliSubtreeStrategy, CopyArgs, MoveArgs};
mod family;
pub use branch::{BranchArgs, BranchCommand};
pub use family::FamilyArgs;
mod hooks;
mod inspect;
mod internal;
mod shell;
mod step;
mod syncdb;
pub use syncdb::SyncDbArgs;
mod lifecycle;
#[cfg(test)]
mod tests;
mod trash;
pub use lifecycle::{ResourcesArgs, ResourcesSubcommand, SleepArgs, WakeArgs};
mod history_ops;
mod local_history;
mod local_history_render;
pub use local_history::HistoryArgs;
mod remote;
pub use history_ops::*;
pub use remote::{FetchArgs, PullArgs, RemotePushArgs};
mod verbs;
pub use verbs::{
    AdvanceArgs, ApprovalsArgs, ApprovalsSubcommand, DiffArgs, PublishArgs, RebaseArgs,
    RelocateArgs, SquashArgs, StatusArgs, SwapArgs, UndoArgs,
};
const TASK_GROUPED_AFTER_HELP: &str = "Task Groups:
  Worktrees:             switch, init, remove, relocate, swap, sleep, wake, branch
  Changes & Integration: diff, squash, rebase, advance, merge, publish
  Inspection & Recovery: status, list, family, undo, trash, df, doctor
  Agents & Maintenance:  agent, prune, hooks, resources, shell, for-each";

pub use hooks::{HookMode, HookRunArgs, HooksArgs, HooksSubcommand};
pub use inspect::{
    DfArgs, EvalArgs, EvalContext, ForEachArgs, ListSort, StatuslineArgs, StatuslineFormat,
};
pub use internal::{InternalArgs, InternalSubcommand};
pub use shell::{ProfileArgs, ShellArgs, ShellInitArgs, ShellSubcommand};
pub use step::{PushArgs, StepArgs, StepSubcommand};
pub use trash::{TrashArgs, TrashSubcommand};

pub use dispatch::{HostHooks, print_bare_tty_summary, run_from_args, run_from_args_with_host};

/// Type alias matching external callers expecting `Cli`.
///
/// ```
/// use clap::Parser;
/// assert!(vibe_wt::cli::Cli::try_parse_from(["vwt", "list"]).is_ok());
/// ```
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
    version = concat!(env!("CARGO_PKG_VERSION"), " (", env!("VIBE_BUILD_COMMIT"), ")"),
    long_about = None,
about="Create, inspect and manage Git worktrees", after_help=TASK_GROUPED_AFTER_HELP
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

    /// Approve repository hooks and bulk hook approval for this invocation without saving permanently.
    #[arg(short = 'y', long = "yes", global = true)]
    pub yes: bool,

    /// Emit structured JSON on stdout.
    #[arg(long, global = true, conflicts_with = "quiet")]
    pub json: bool,

    /// Enable verbose diagnostics on stderr.
    #[arg(short = 'v', long = "verbose", global = true, hide = true)]
    pub verbose: bool,

    /// Use deterministic text without prompts or animation.
    #[arg(long, alias = "simple", global = true)]
    pub plain: bool,
    /// Disable network access.
    #[arg(long, global = true)]
    pub offline: bool,
    /// Suppress human status messages.
    #[arg(short = 'q', long, global = true)]
    pub quiet: bool,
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
#[command(long_about = None)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub enum WtCommand {
    /// Save and restore selected local changes.
    Shelf(ShelfArgs),
    /// Inspect commit history.
    Log(LogArgs),
    /// Browse and restore local file history.
    #[command(long_about = None)]
    History(HistoryArgs),
    /// List, create or delete local tags.
    Tag(TagArgs),
    /// Inspect and resolve in-progress Git conflicts.
    Conflicts(ConflictsArgs),
    /// Copy a subtree.
    Copy(CopyArgs),
    /// Move a subtree.
    Move(MoveArgs),
    /// Inspect and manage local branches.
    Branch(BranchArgs),
    /// Organize tracked changes into named lists.
    Changelist(ChangelistArgs),
    /// Commit selected changes.
    Commit(CommitArgs),
    /// Apply commits in the specified order.
    CherryPick(SequenceArgs),
    /// Reverse changes introduced by commits.
    Revert(SequenceArgs),
    /// Move HEAD and optionally reset the index and worktree.
    Reset(ResetArgs),
    /// Refresh remote-tracking refs.
    Fetch(FetchArgs),
    /// Integrate the upstream branch by merge or rebase.
    Pull(PullArgs),
    /// Publish the current branch to one remote.
    Push(RemotePushArgs),
    /// Replace a commit message and replay descendants.
    Reword(RewordArgs),
    /// Remove selected commits and replay descendants.
    Drop(DropArgs),
    /// Reversibly roll back selected changes.
    Rollback(RollbackArgs),
    /// Reconcile the family database with Git and publish its JSON shadow.
    #[command(name = "syncdb", hide = true)]
    Syncdb(SyncDbArgs),
    /// Inspect or edit worktree family relationships.
    Family(FamilyArgs),
    /// Launch an agent in a worktree.
    Agent(agent_forward::AgentForwardArgs),
    /// Initialize and hydrate the current worktree (Orca / `git worktree add` ready).
    Init(InitArgs),
    /// Switch to an existing worktree or create a new branch worktree (`^`, `@`, `-`).
    Switch(SwitchArgs),
    /// Show changes against a base
    Diff(DiffArgs),
    /// Combine commits into one
    Squash(SquashArgs),
    /// Replay commits on a new base
    Rebase(RebaseArgs),
    /// Fast-forward the target local branch like merge, without hooks or worktree cleanup
    Advance(AdvanceArgs),
    /// Push a worktree branch to a remote
    Publish(PublishArgs),
    /// Exchange the primary and linked worktrees
    Swap(SwapArgs),
    /// Relocate a linked worktree folder on disk
    Relocate(RelocateArgs),
    /// Inspect a checkout and suggested actions.
    Status(StatusArgs),
    /// Evict regenerable worktree caches.
    Sleep(SleepArgs),
    /// Rehydrate a sleeping worktree.
    Wake(WakeArgs),
    /// Inspect resources and retry failed releases.
    Resources(ResourcesArgs),
    /// Undo a local operation or list history.
    Undo(UndoArgs),
    /// Check your Git and worktree configuration.
    Doctor(DoctorArgs),
    /// List worktrees and their status.
    List(ListArgs),
    /// Remove a worktree after checking for unsaved work.
    Remove(RemoveArgs),
    /// Prune integrated worktrees older than `--min-age` and reclaim orphaned slots.
    Prune(PruneArgs),
    /// Integrate changes into the target branch.
    Merge(MergeArgs),
    /// Show disk usage by worktree.
    Df(DfArgs),
    /// Emit a hardened shell wrapper (`bash`, `zsh`, `fish`, `pwsh`).
    #[command(hide = true)]
    ShellInit(ShellInitArgs),
    /// Execute a command directly across every live worktree with JSON context on stdin.
    ForEach(ForEachArgs),
    /// Inspect, add, or clear machine-local hook approvals in `approvals.toml`.
    #[command(hide = true)]
    Approvals(ApprovalsArgs),
    /// Manage shell profile integration.
    Shell(ShellArgs),
    /// Evaluate a template.
    Eval(EvalArgs),
    /// Inspect or cancel hook runs.
    Hooks(HooksArgs),
    /// Run one atomic worktree operation.
    #[command(hide = true)]
    Step(StepArgs),
    /// Inspect or empty staged trash.
    Trash(TrashArgs),
    /// Read the cached status snapshot.
    Statusline(StatuslineArgs),
    /// Recover a shell whose worktree no longer exists.
    Recover,
    /// Hidden internal maintenance subcommands.
    #[command(hide = true)]
    Internal(InternalArgs),
}

/// Filesystem and storage diagnostics; uses the global output and configuration options.
#[derive(Debug, Clone, Args)]
#[command(long_about = None)]
#[specmark::spec(
    documents = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct DoctorArgs {}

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
#[command(long_about = None)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct InitArgs {
    /// Replace existing hydrated files instead of preserving them.
    #[arg(short = 'f', long = "force")]
    pub force: bool,

    /// Lifecycle hook execution mode.
    #[command(flatten)]
    pub hooks: HookRunArgs,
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
#[command(long_about = None)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct SwitchArgs {
    /// Switch branch in the current physical place.
    #[arg(long, conflicts_with = "in_place", conflicts_with_all = ["path", "clobber", "child", "no_stash", "link_mode", "no_init", "until"])]
    pub here: bool,
    /// Switch branch in the selected physical place.
    #[arg(long = "in", value_name = "PLACE", conflicts_with = "here", conflicts_with_all = ["path", "clobber", "child", "no_stash", "link_mode", "no_init", "until"])]
    pub in_place: Option<String>,
    /// Lifetime for a new checkout: merged, agent-exit, pr-closed, manual or duration.
    #[arg(long)]
    pub until: Option<String>,
    /// Preview target worktree resolution, slot, and hydration without modifying disk or refs.
    #[arg(long = "dry-run")]
    pub dry_run: bool,

    /// Lifecycle hook execution mode.
    #[command(flatten)]
    pub hooks: HookRunArgs,
    /// Branch name, worktree path, or shorthand (`^`, `@`, `-`).
    pub target: Option<String>,
    /// Create a new branch and worktree.
    #[arg(short = 'c', long = "create")]
    pub create: bool,
    /// Create a fresh child of the calling worktree.
    #[arg(long, conflicts_with = "base")]
    pub child: bool,
    /// Start the child from committed files only.
    #[arg(long, requires = "child")]
    pub no_stash: bool,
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
#[command(long_about = None)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct ListArgs {
    /// Maximum rows to display.
    #[arg(long)]
    pub limit: Option<usize>,
    /// Order worktrees by the selected column.
    #[arg(long, value_enum)]
    pub sort: Option<ListSort>,
    /// Maximum cached data age.
    #[arg(long)]
    pub stale: Option<String>,
    /// List only dirty worktrees.
    #[arg(long)]
    pub only_dirty: bool,
    /// List only integrated worktrees.
    #[arg(long)]
    pub only_merged: bool,
    /// Include disk usage.
    #[arg(long)]
    pub disk: bool,
    /// Include CI status.
    #[arg(long)]
    pub ci: bool,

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
#[command(long_about = None)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct RemoveArgs {
    /// Preview safety gates, backup ref, and branch deletion without removing anything.
    #[arg(long = "dry-run")]
    pub dry_run: bool,

    /// Promote direct children to their surviving ancestor.
    #[arg(long, conflicts_with = "recursive")]
    pub reparent: bool,
    /// Remove the entire worktree subtree, leaves first.
    #[arg(long)]
    pub recursive: bool,
    /// Inspect all users instead of just this user on Linux.
    #[arg(long)]
    pub strict_locks: bool,
    /// Dispose of the worktree immediately rather than retaining it in trash.
    #[arg(long, conflicts_with = "reap")]
    pub purge_now: bool,
    #[arg(long, hide = true)]
    pub reap: bool,
    /// Request separate confirmation before terminating verified holders.
    #[arg(long)]
    pub kill_holders: bool,
    /// Confirm termination of open file holders.
    #[arg(long, requires = "kill_holders")]
    pub confirm_kill: bool,
    /// Wait for holders up to this duration.
    #[arg(long = "wait-holders", alias = "wait", value_name = "DURATION")]
    pub wait: Option<String>,

    /// Target branch name, worktree path, or `@` (defaults to current worktree).
    pub target: Option<String>,
    /// Allow removing a dirty worktree after recording `refs/vwt/backup/<branch>/<ts>`. Gitignored files are not backed up.
    #[arg(short = 'f', long = "force")]
    pub force: bool,
    /// Allow deleting unmerged branches or the default branch (`-D`/`--force-delete`).
    #[arg(short = 'D', long = "force-delete")]
    pub force_delete: bool,
    /// Retain the local git branch after removing the worktree.
    #[arg(long = "keep-branch")]
    pub keep_branch: bool,
    /// Drain trash synchronously in the foreground.
    #[arg(long, hide = true)]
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
#[command(long_about = None)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct PruneArgs {
    /// Also prune integrated local branches without a checkout.
    #[arg(long)]
    pub branches: bool,
    /// Preview integrated worktrees without deleting them.
    #[arg(long = "dry-run")]
    pub dry_run: bool,
    /// Minimum age before pruning (`0s`, `30m`, `2h`, `1d`, or seconds; default `1d`).
    #[arg(long = "min-age", default_value = "1d")]
    pub min_age: String,
    /// Drain staged trash synchronously in the foreground.
    #[arg(long, hide = true)]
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
#[command(long_about = None)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct MergeArgs {
    /// Merge a deferred or shelved local branch.
    #[arg(long = "branch", value_name = "BRANCH")]
    pub branch: Option<String>,
    /// Carry selected files outside Git into the target checkout.
    #[arg(long = "carry", value_name = "PATH")]
    pub carry: Vec<PathBuf>,
    /// Immediately purge a removed source worktree.
    #[arg(long)]
    pub purge_now: bool,
    /// Preview merge target, ancestry, and worktree disposition without modifying refs or trees.
    #[arg(long = "dry-run")]
    pub dry_run: bool,

    #[command(flatten)]
    pub hooks: HookRunArgs,

    /// Named alternative to the positional target branch.
    #[arg(long = "target", conflicts_with = "target", value_name = "BRANCH")]
    pub named_target: Option<String>,
    /// Target branch (defaults to the living parent for a family child).
    pub target: Option<String>,
    /// Rebase onto target (`--no-update-refs`) before advancing.
    #[arg(long = "rebase")]
    pub rebase: bool,
    /// Squash branch changes into one commit after recording `refs/vwt/backup/<branch>/<ts>`.
    #[arg(long = "squash")]
    pub squash: bool,
    /// Commit message used with `--squash`.
    #[arg(short = 'm', long = "message", requires = "squash")]
    pub message: Option<String>,
    /// Preserve the source worktree after merging.
    #[arg(long = "keep", alias = "no-remove")]
    pub keep: bool,
}

#[test]
fn version_includes_build_commit() {
    let commit = env!("VIBE_BUILD_COMMIT");
    assert!(!commit.is_empty());
    let version = WtCli::try_parse_from(["vwt", "--version"]).unwrap_err();
    assert_eq!(version.kind(), clap::error::ErrorKind::DisplayVersion);
    assert!(version.to_string().contains(&format!("({commit})")));
}

specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use crate::{WtEnv, WtResult, display::DisplayPolicy, ops_subtree::*};
use clap::{Args, ValueEnum};
use std::path::Path;
/// Select physical or logical lineage.
/// ```
/// use vibe_wt::cli::CliSubtreeBy;
/// ```
#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum CliSubtreeBy {
    Place,
    Branch,
}
impl From<CliSubtreeBy> for SubtreeBy {
    fn from(v: CliSubtreeBy) -> Self {
        match v {
            CliSubtreeBy::Place => Self::Place,
            CliSubtreeBy::Branch => Self::Branch,
        }
    }
}
/// Preserve ancestry or accumulate ancestor changes.
/// ```
/// use vibe_wt::cli::CliSubtreeStrategy;
/// ```
#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum CliSubtreeStrategy {
    AsIs,
    Accumulate,
}
impl From<CliSubtreeStrategy> for SubtreeStrategy {
    fn from(v: CliSubtreeStrategy) -> Self {
        match v {
            CliSubtreeStrategy::AsIs => Self::AsIs,
            CliSubtreeStrategy::Accumulate => Self::Accumulate,
        }
    }
}
/// Copy a subtree into independent branches and optional worktrees.
/// ```
/// use vibe_wt::cli::CopyArgs;
/// ```
#[derive(Debug, Clone, Args)]
#[command(long_about = None)]
pub struct CopyArgs {
    pub target: String,
    #[arg(long = "to", alias = "onto")]
    pub to: String,
    #[arg(long, value_enum, default_value_t = CliSubtreeBy::Place)]
    pub by: CliSubtreeBy,
    #[arg(long, value_enum, default_value_t = CliSubtreeStrategy::AsIs)]
    pub strategy: CliSubtreeStrategy,
    #[arg(long, default_value = "{name}-copy")]
    pub name: String,
    #[arg(long)]
    pub worktrees: bool,
    #[arg(long)]
    pub with_uncommitted: bool,
    #[arg(long)]
    pub all_living: bool,
    #[arg(long)]
    pub include_dependents: bool,
    #[arg(long)]
    pub run_hooks: bool,
    #[arg(long = "dry-run")]
    pub dry_run: bool,
}
/// Move subtree lineage and optionally rewrite its history.
/// ```
/// use vibe_wt::cli::MoveArgs;
/// ```
#[derive(Debug, Clone, Args)]
#[command(long_about = None)]
pub struct MoveArgs {
    pub target: String,
    #[arg(long = "to", alias = "onto")]
    pub to: String,
    #[arg(long, value_enum, default_value_t = CliSubtreeBy::Place)]
    pub by: CliSubtreeBy,
    #[arg(long, value_enum, default_value_t = CliSubtreeStrategy::AsIs)]
    pub strategy: CliSubtreeStrategy,
    #[arg(long)]
    pub only_root: bool,
    #[arg(long)]
    pub include_dependents: bool,
    #[arg(long = "dry-run")]
    pub dry_run: bool,
}
fn render(
    value: &impl serde::Serialize,
    count: usize,
    verb: &str,
    dry: bool,
    policy: DisplayPolicy,
) -> WtResult<()> {
    match policy {
        DisplayPolicy::Json => println!(
            "{}",
            serde_json::to_string(value).map_err(|e| crate::WtError::InvalidInput {
                field: "subtree-output".into(),
                reason: e.to_string()
            })?
        ),
        DisplayPolicy::Quiet => (),
        _ => println!(
            "{} {verb}: {count} branches",
            if dry { "Preview" } else { "Completed" }
        ),
    }
    Ok(())
}
pub(super) fn run_copy(cwd: &Path, env: &WtEnv, a: CopyArgs, p: DisplayPolicy) -> WtResult<()> {
    let r = run_subtree_copy(
        cwd,
        env,
        &SubtreeCopyOptions {
            selector: a.target,
            to: a.to,
            by: a.by.into(),
            strategy: a.strategy.into(),
            name_template: a.name,
            create_worktrees: a.worktrees,
            with_uncommitted: a.with_uncommitted,
            all_living_branches: a.all_living,
            include_dependents: a.include_dependents,
            run_hooks: a.run_hooks,
            dry_run: a.dry_run,
        },
    )?;
    render(&r, r.copied.len(), "copy", r.dry_run, p)
}
pub(super) fn run_move(cwd: &Path, env: &WtEnv, a: MoveArgs, p: DisplayPolicy) -> WtResult<()> {
    let r = run_subtree_move(
        cwd,
        env,
        &SubtreeMoveOptions {
            selector: a.target,
            to: a.to,
            by: a.by.into(),
            strategy: a.strategy.into(),
            descendants_together: !a.only_root,
            include_dependents: a.include_dependents,
            dry_run: a.dry_run,
        },
    )?;
    render(&r, r.moved_branches.len(), "move", r.dry_run, p)
}

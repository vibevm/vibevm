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
    Own,
}
impl From<CliSubtreeStrategy> for SubtreeStrategy {
    fn from(v: CliSubtreeStrategy) -> Self {
        match v {
            CliSubtreeStrategy::AsIs => Self::AsIs,
            CliSubtreeStrategy::Accumulate => Self::Accumulate,
            CliSubtreeStrategy::Own => Self::Own,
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
    #[arg(required_unless_present_any = ["continue", "abort"])]
    pub target: Option<String>,
    #[arg(long = "to", alias = "onto", required_unless_present_any = ["continue", "abort"])]
    pub to: Option<String>,
    #[arg(long = "continue", id = "continue", conflicts_with = "abort")]
    pub continuing: bool,
    #[arg(long)]
    pub abort: bool,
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
    #[arg(long)]
    pub catch_up: bool,
    #[arg(required_unless_present_any = ["continue", "abort"])]
    pub target: Option<String>,
    #[arg(long = "to", alias = "onto", required_unless_present_any = ["continue", "abort"])]
    pub to: Option<String>,
    #[arg(long = "continue", id = "continue", conflicts_with = "abort")]
    pub continuing: bool,
    #[arg(long)]
    pub abort: bool,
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
fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}
fn render(
    out: SubtreeReplayOutcome,
    verb: &str,
    policy: DisplayPolicy,
    catch_up: bool,
) -> WtResult<()> {
    if policy == DisplayPolicy::Quiet {
        return Ok(());
    }
    if policy == DisplayPolicy::Json {
        let value = match &out {
            SubtreeReplayOutcome::Completed(r) => serde_json::to_value(r),
            SubtreeReplayOutcome::CopyCompleted(r) => serde_json::to_value(r),
            SubtreeReplayOutcome::HaltedOnConflict(r) => serde_json::to_value(r),
        }
        .map_err(|e| crate::WtError::InvalidInput {
            field: "subtree-output".into(),
            reason: e.to_string(),
        })?;
        println!("{value}");
        return Ok(());
    }
    let (dry, strategy, dst, preview, names) = match &out {
        SubtreeReplayOutcome::Completed(r) => (
            r.dry_run,
            r.strategy,
            &r.destination_branch,
            &r.preview,
            r.moved_branches
                .iter()
                .map(|b| b.branch.as_str())
                .collect::<Vec<_>>(),
        ),
        SubtreeReplayOutcome::CopyCompleted(r) => (
            r.dry_run,
            r.strategy,
            &r.destination_branch,
            &r.preview,
            r.copied.iter().map(|b| b.source_branch.as_str()).collect(),
        ),
        SubtreeReplayOutcome::HaltedOnConflict(r) => {
            println!(
                "Halted on {} in {}",
                r.halted_branch,
                r.halted_worktree.display()
            );
            for e in &r.conflicts {
                println!("Conflict: {}", e.rel_path);
            }
            println!("Completed siblings: {}", r.completed_branches.join(", "));
            println!("Skipped descendants: {}", r.skipped_descendants.join(", "));
            println!("vwt {verb} --continue / vwt {verb} --abort");
            return Ok(());
        }
    };
    let strategy_name = match strategy {
        SubtreeStrategy::AsIs => "as-is",
        SubtreeStrategy::Accumulate => "accumulate",
        SubtreeStrategy::Own if catch_up => "own, catch-up",
        SubtreeStrategy::Own => "own",
    };
    let root = names.first().copied().unwrap_or("subtree");
    let action = if dry {
        if verb == "copy" {
            "Would copy"
        } else {
            "Would move"
        }
    } else if verb == "copy" {
        "Copied"
    } else {
        "Moved"
    };
    let count = plural(names.len(), "branch", "branches");
    let commits = plural(preview.commit_count, "commit", "commits");
    let history = if strategy == SubtreeStrategy::AsIs {
        "history unchanged".into()
    } else if dry {
        format!("{commits} would be rewritten")
    } else {
        format!("{commits} rewritten")
    };
    println!("{action} {root} onto {dst} ({strategy_name}): {count}, {history}");
    if dry {
        println!("Branches: {}", names.join(", "));
        println!("Nothing was changed (dry run)");
    } else {
        println!("Undo: vwt undo");
    }
    Ok(())
}
pub(super) fn run_copy(cwd: &Path, env: &WtEnv, a: CopyArgs, p: DisplayPolicy) -> WtResult<()> {
    if a.abort {
        abort_subtree_own(cwd, env)?;
        return Ok(());
    }
    if a.continuing {
        return render(continue_subtree_own(cwd, env)?, "copy", p, false);
    }
    let r = run_subtree_copy_own_outcome(
        cwd,
        env,
        &SubtreeCopyOptions {
            selector: a.target.unwrap_or_default(),
            to: a.to.unwrap_or_default(),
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
    render(r, "copy", p, false)
}
pub(super) fn run_move(cwd: &Path, env: &WtEnv, a: MoveArgs, p: DisplayPolicy) -> WtResult<()> {
    if a.abort {
        abort_subtree_own(cwd, env)?;
        return Ok(());
    }
    if a.continuing {
        let r = continue_subtree_own(cwd, env)?;
        let catch_up = if let SubtreeReplayOutcome::Completed(report) = &r {
            let repo = crate::RepoContext::discover(cwd)?;
            crate::ops_journal::list_entries(&repo.git_common_dir)?
                .iter()
                .any(|entry| {
                    report.journal_op_id.as_ref() == Some(&entry.op_id)
                        && entry.summary.ends_with("(own, catch-up)")
                })
        } else {
            false
        };
        return render(r, "move", p, catch_up);
    }
    let r = run_subtree_move_with_catch_up(
        cwd,
        env,
        &SubtreeCatchUpOptions {
            catch_up: a.catch_up,
            base: SubtreeMoveOptions {
                selector: a.target.unwrap_or_default(),
                to: a.to.unwrap_or_default(),
                by: a.by.into(),
                strategy: a.strategy.into(),
                descendants_together: !a.only_root,
                include_dependents: a.include_dependents,
                dry_run: a.dry_run,
            },
        },
    )?;
    render(r, "move", p, a.catch_up)
}

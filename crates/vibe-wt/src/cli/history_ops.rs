//! History commands and interactive replay lifecycle.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::{RebaseArgs, SquashArgs, dispatch::print_json};
use crate::{
    WtError, WtResult,
    display::{DisplayPolicy, safe_text},
    git_client::{self, HistoryOpReport, ResetMode},
    replay_core::*,
};
use clap::Args;
use std::path::Path;

/// Commits to apply or reverse in order.
/// ```
/// use vibe_wt::cli::SequenceArgs;
/// ```
#[derive(Debug, Clone, Args)]
#[command(long_about = None)]
pub struct SequenceArgs {
    #[arg(required = true)]
    pub commits: Vec<String>,
    #[arg(long)]
    pub dry_run: bool,
}

/// Move the branch tip, resetting the index by default.
/// ```
/// use vibe_wt::cli::ResetArgs;
/// ```
#[derive(Debug, Clone, Args)]
#[command(long_about = None)]
pub struct ResetArgs {
    pub target: String,
    #[arg(long, conflicts_with_all = ["mixed", "hard"])]
    pub soft: bool,
    #[arg(long, conflicts_with = "hard")]
    pub mixed: bool,
    #[arg(long)]
    pub hard: bool,
    #[arg(long)]
    pub allow_pushed: bool,
    #[arg(long)]
    pub dry_run: bool,
}

/// Replace one message without losing subsequent commits.
/// ```
/// use vibe_wt::cli::RewordArgs;
/// ```
#[derive(Debug, Clone, Args)]
#[command(long_about = None)]
pub struct RewordArgs {
    pub commit: String,
    #[arg(short, long)]
    pub message: String,
    #[arg(long)]
    pub allow_pushed: bool,
    #[arg(long)]
    pub dry_run: bool,
}

/// Remove one or more commits from linear history.
/// ```
/// use vibe_wt::cli::DropArgs;
/// ```
#[derive(Debug, Clone, Args)]
#[command(long_about = None)]
pub struct DropArgs {
    #[arg(required = true)]
    pub commits: Vec<String>,
    #[arg(long)]
    pub allow_pushed: bool,
    #[arg(long)]
    pub dry_run: bool,
}

fn evidence(pushed: &[String], children: &[String]) {
    for name in pushed {
        let name = name.strip_prefix("refs/remotes/").unwrap_or(name);
        println!("Warning: pushed to {}", safe_text(name));
    }
    for name in children {
        let name = name.strip_prefix("refs/heads/").unwrap_or(name);
        println!("Child needs alignment: {}", safe_text(name));
    }
}

fn history(
    r: HistoryOpReport,
    p: DisplayPolicy,
    count: usize,
    reset: Option<(ResetMode, String)>,
) -> WtResult<()> {
    if p == DisplayPolicy::Json {
        if let Some((mode, target)) = reset {
            let mut value = serde_json::json!(r);
            value["mode"] = serde_json::json!(mode);
            value["target"] = target.into();
            return print_json(&value);
        }
        return print_json(&r);
    }
    if p == DisplayPolicy::Quiet {
        return Ok(());
    }
    let branch = safe_text(
        r.branch
            .as_deref()
            .unwrap_or("HEAD")
            .trim_start_matches("refs/heads/"),
    );
    let pick = r.verb == "cherry-pick";
    if r.halted_conflict {
        let verb = if pick { "Cherry-pick" } else { "Revert" };
        println!("{verb} halted on conflict — resolve and run vwt conflicts continue or abort");
        return Ok(());
    }
    let noun = if count == 1 { "commit" } else { "commits" };
    let summary = if let Some((mode, target)) = reset {
        format!("Reset {branch} ({mode:?}) to {}", safe_text(&target))
    } else if pick {
        format!("Cherry-picked {count} {noun} onto {branch}")
    } else {
        format!("Reverted {count} {noun} on {branch}")
    };
    if r.dry_run {
        println!("Preview: {summary}");
    } else {
        println!(
            "{summary} ({} -> {})",
            &r.before_oid[..7],
            &r.after_oid[..7]
        );
    }
    evidence(&r.pushed_refs, &r.aligned_children);
    if r.shelf_id.is_some() {
        println!("Working tree changes saved to shelf (restored by vwt undo)");
    }
    if !r.dry_run {
        println!("Undo: vwt undo");
    }
    Ok(())
}

pub(super) fn cherry_pick(path: &Path, c: SequenceArgs, p: DisplayPolicy) -> WtResult<()> {
    history(
        git_client::cherry_pick_commits(path, &c.commits, c.dry_run)?,
        p,
        c.commits.len(),
        None,
    )
}
pub(super) fn revert(path: &Path, c: SequenceArgs, p: DisplayPolicy) -> WtResult<()> {
    history(
        git_client::revert_commits(path, &c.commits, c.dry_run)?,
        p,
        c.commits.len(),
        None,
    )
}
pub(super) fn reset(path: &Path, c: ResetArgs, p: DisplayPolicy) -> WtResult<()> {
    let mode = if c.soft {
        ResetMode::Soft
    } else if c.hard {
        ResetMode::Hard
    } else {
        ResetMode::Mixed
    };
    history(
        git_client::reset_branch(path, &c.target, mode, c.allow_pushed, c.dry_run)?,
        p,
        1,
        Some((mode, c.target)),
    )
}

fn render(label: &str, outcome: RewritePlanOutcome, policy: DisplayPolicy) -> WtResult<()> {
    use RebaseOutcome::*;
    use RewritePlanOutcome::*;
    if policy == DisplayPolicy::Json {
        return match outcome {
            Preview(v) => print_json(&v),
            Executed(v) => print_json(&v),
        };
    }
    if policy == DisplayPolicy::Quiet {
        return Ok(());
    }
    match outcome {
        Preview(v) => {
            println!(
                "{label} preview: {} onto {}",
                safe_text(&v.branch),
                &v.onto_oid[..7]
            );
            for s in v.steps {
                println!(
                    "  {:?} {} {}",
                    s.action,
                    &s.source_oid[..7],
                    safe_text(s.resulting_subject.as_ref().unwrap_or(&s.subject))
                );
            }
            if let Some(s) = v.safety.sibling_conflict {
                println!("Blocked: {}", safe_text(&s.reason));
            }
            let children = v
                .safety
                .child_branches
                .into_iter()
                .map(|b| b.branch)
                .collect::<Vec<_>>();
            evidence(&v.safety.pushed_refs, &children);
        }
        Executed(Completed {
            before_oid,
            after_oid,
            aligned_children,
            ..
        }) => {
            println!(
                "{label} completed ({} -> {})",
                &before_oid[..7],
                &after_oid[..7]
            );
            evidence(&[], &aligned_children);
            println!("Undo: vwt undo");
        }
        Executed(HaltedConflict { .. }) => println!(
            "{label} halted on conflict — resolve and stage, then run vwt rebase --continue or vwt rebase --abort"
        ),
        Executed(HaltedEdit { .. }) => println!(
            "{label} halted for edit — amend, then run vwt rebase --continue or vwt rebase --abort"
        ),
    }
    Ok(())
}

pub(super) fn reword(path: &Path, c: RewordArgs, p: DisplayPolicy) -> WtResult<()> {
    render(
        "Reword",
        reword_commit(path, &c.commit, &c.message, c.allow_pushed, c.dry_run)?,
        p,
    )
}
pub(super) fn drop_cli(path: &Path, c: DropArgs, p: DisplayPolicy) -> WtResult<()> {
    render(
        "Drop",
        drop_commits(path, &c.commits, c.allow_pushed, c.dry_run)?,
        p,
    )
}
pub(super) fn squash_commits_cli(path: &Path, c: SquashArgs, p: DisplayPolicy) -> WtResult<()> {
    render(
        "Squash",
        squash_commits(
            path,
            &c.commits,
            c.message.as_deref(),
            c.allow_pushed,
            c.dry_run,
        )?,
        p,
    )
}

fn invalid(reason: &str) -> WtError {
    WtError::InvalidInput {
        field: "rebase".into(),
        reason: reason.into(),
    }
}
fn step(value: &str) -> WtResult<RebaseStep> {
    use RebaseAction::*;
    let mut fields = value.splitn(3, ':');
    let action = match fields.next() {
        Some("pick") => Pick,
        Some("reword") => Reword,
        Some("squash") => Squash,
        Some("fixup") => Fixup,
        Some("edit") => Edit,
        Some("drop") => Drop,
        _ => {
            return Err(invalid(
                "expected pick, reword, squash, fixup, edit or drop",
            ));
        }
    };
    let oid = fields
        .next()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| invalid("expected action:oid[:message]"))?;
    let new_message = fields.next().map(str::to_owned);
    if action != Reword && new_message.is_some() {
        return Err(invalid("only reword accepts a message"));
    }
    Ok(RebaseStep {
        action,
        oid: oid.into(),
        new_message,
    })
}

pub(super) fn interactive(path: &Path, c: RebaseArgs, p: DisplayPolicy) -> WtResult<()> {
    use RewritePlanOutcome::*;
    let result = if c.r#continue {
        Executed(continue_interactive_rebase(path)?)
    } else if c.abort || c.recover {
        let status = if c.abort {
            abort_interactive_rebase(path)?;
            "Rebase aborted"
        } else if let Some(v) = recover_interactive_rebase(path)? {
            return render("Rebase", Executed(v), p);
        } else {
            "No active rebase remains"
        };
        if p == DisplayPolicy::Json {
            return print_json(&serde_json::json!({"status":status}));
        }
        if p != DisplayPolicy::Quiet {
            println!("{status}");
        }
        return Ok(());
    } else {
        let onto_oid = c
            .target
            .ok_or_else(|| invalid("interactive rebase requires a target"))?;
        let steps = if c.step.is_empty() {
            pick_range(path, &onto_oid)?
        } else {
            c.step.iter().map(|s| step(s)).collect::<WtResult<_>>()?
        };
        let plan = RebasePlan {
            onto_oid,
            steps,
            allow_pushed: c.allow_pushed,
        };
        if c.dry_run {
            Preview(preview_interactive_rebase(path, &plan)?)
        } else {
            Executed(start_interactive_rebase(path, &plan)?)
        }
    };
    render("Rebase", result, p)
}

#![deny(unsafe_code)]
//! History commands and interactive replay lifecycle.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::{RebaseArgs, SquashArgs, dispatch::print_json};
use crate::{
    WtError, WtResult,
    display::{DisplayPolicy, safe_text},
    git_client::{self, HistoryOpReport, ResetMode, history_ops::attachment},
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

fn evidence(
    policy: DisplayPolicy,
    path: &Path,
    parent: &str,
    pushed: &[String],
    children: &[String],
) {
    for name in pushed {
        let name = name.strip_prefix("refs/remotes/").unwrap_or(name);
        if let Some(mut h) = crate::display::human(policy) {
            h.label(
                crate::display::Role::Warning,
                "vwt warning: ",
                &format!("Pushed to {name}"),
                13,
            )
        } else {
            println!("Warning: pushed to {}", safe_text(name));
        }
    }
    if children.is_empty() {
        return;
    }
    let family = crate::RepoContext::discover(path).ok().and_then(|r| {
        crate::family::FamilyStore::new(&r.git_common_dir)
            .read()
            .ok()
    });
    for name in children {
        let name = name.strip_prefix("refs/heads/").unwrap_or(name);
        let place = family
            .as_ref()
            .and_then(|doc| {
                doc.places
                    .values()
                    .find(|p| p.attachment.attached_branch() == Some(name))
            })
            .map(|p| format!(" in {}", safe_text(&p.id)))
            .unwrap_or_default();
        println!(
            "Child needs alignment: {} (run: vwt rebase {parent}{place})",
            safe_text(name)
        );
    }
}

fn history(
    path: &Path,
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
    let noun = noun(count);
    let before = &r.before_oid[..7];
    let after = &r.after_oid[..7];
    if let Some(mut h) = crate::display::human(p) {
        let a = h.arrow();
        let summary = if let Some((mode, _)) = &reset {
            let verb = if r.dry_run { "Would reset" } else { "Reset" };
            format!(
                "{verb} {branch} ({before} {a} {after}, {})",
                format!("{mode:?}").to_lowercase()
            )
        } else {
            let verb = match (pick, r.dry_run) {
                (true, true) => "Would cherry-pick",
                (true, false) => "Cherry-picked",
                (false, true) => "Would revert",
                _ => "Reverted",
            };
            let delta = if r.dry_run {
                String::new()
            } else {
                format!(" ({before} {a} {after})")
            };
            format!("{verb} {count} {noun} on {branch}{delta}")
        };
        evidence(p, path, &branch, &r.pushed_refs, &r.aligned_children);
        if r.shelf_id.is_some() {
            h.paragraph(
                "",
                if r.dry_run {
                    "Would save working tree changes to a shelf."
                } else {
                    "Working tree changes saved to a shelf."
                },
                2,
            )
        }
        h.finish(&summary, !r.dry_run);
        return Ok(());
    }
    if let Some((mode, _)) = reset {
        let mode = format!("{mode:?}").to_lowercase();
        if r.dry_run {
            println!("Would reset {branch} to {after} ({mode})");
        } else {
            println!("Reset {branch} to {after} ({mode}), was {before}");
        }
    } else {
        let (verb, prep) = match (pick, r.dry_run) {
            (true, true) => ("Would cherry-pick", "onto"),
            (true, false) => ("Cherry-picked", "onto"),
            (false, true) => ("Would revert", "on"),
            (false, false) => ("Reverted", "on"),
        };
        let delta = if r.dry_run {
            String::new()
        } else {
            format!(" ({before} → {after})")
        };
        println!("{verb} {count} {noun} {prep} {branch}{delta}");
    }
    evidence(p, path, &branch, &r.pushed_refs, &r.aligned_children);
    if r.shelf_id.is_some() {
        println!("Working tree changes saved to shelf (restored by vwt undo)");
    }
    if !r.dry_run {
        println!("Undo: vwt undo");
    }
    Ok(())
}

fn refusal(path: &Path, p: DisplayPolicy, verb: &str, mut e: WtError) -> WtError {
    if p == DisplayPolicy::Json {
        return e;
    }
    if matches!(&e, WtError::MergePrecondition {reason} if reason.contains("sibling worktree conflict"))
        && let Ok(r) = crate::RepoContext::discover(path)
        && let Some(root) = &r.worktree_root
        && let Err(gate @ WtError::SafetyGate { .. }) = attachment(&r, root)
    {
        e = gate;
    }
    if let WtError::SafetyGate { gate, reason, .. } = &mut e
        && gate == "sibling-worktree"
    {
        *reason = format!("verb={verb} {reason}");
    }
    e
}
pub(super) fn cherry_pick(path: &Path, c: SequenceArgs, p: DisplayPolicy) -> WtResult<()> {
    history(
        path,
        git_client::cherry_pick_commits(path, &c.commits, c.dry_run)
            .map_err(|e| refusal(path, p, "cherry-pick", e))?,
        p,
        c.commits.len(),
        None,
    )
}
pub(super) fn revert(path: &Path, c: SequenceArgs, p: DisplayPolicy) -> WtResult<()> {
    history(
        path,
        git_client::revert_commits(path, &c.commits, c.dry_run)
            .map_err(|e| refusal(path, p, "revert", e))?,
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
        path,
        git_client::reset_branch(path, &c.target, mode, c.allow_pushed, c.dry_run)
            .map_err(|e| refusal(path, p, "reset", e))?,
        p,
        1,
        Some((mode, c.target)),
    )
}

fn noun(n: usize) -> &'static str {
    if n == 1 { "commit" } else { "commits" }
}
fn render(
    path: &Path,
    label: &str,
    outcome: RewritePlanOutcome,
    policy: DisplayPolicy,
) -> WtResult<()> {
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
            let branch = safe_text(&v.branch);
            let input = v.steps.len();
            let dropped = v.steps.iter().filter(|s| s.drops_commit).count();
            let folds = v
                .steps
                .iter()
                .filter(|s| matches!(s.action, RebaseAction::Squash | RebaseAction::Fixup))
                .count();
            match label {
                "Reword" => {
                    let step = &v.steps[0];
                    println!(
                        "Would reword {} on {branch}: {}",
                        &step.source_oid[..7],
                        safe_text(step.resulting_subject.as_deref().unwrap_or_default())
                    );
                }
                "Drop" => println!("Would drop {dropped} {} on {branch}", noun(dropped)),
                "Squash" => println!("Would squash {} commits on {branch}", folds + 1),
                _ => {
                    println!(
                        "Would rebase {branch} onto {} ({input} commits → {})",
                        &v.onto_oid[..7],
                        input - dropped - folds
                    );
                    for s in v.steps {
                        println!(
                            "  {:?} {} {}",
                            s.action,
                            &s.source_oid[..7],
                            safe_text(s.resulting_subject.as_ref().unwrap_or(&s.subject))
                        );
                    }
                }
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
            evidence(policy, path, &branch, &v.safety.pushed_refs, &children);
        }
        Executed(Completed {
            before_oid,
            after_oid,
            aligned_children,
            branch,
            pushed_refs,
            input_commits: input,
            output_commits: output,
            dropped_commits: dropped,
            reword_subject,
            reword_source_oid,
            ..
        }) => {
            let branch = safe_text(&branch);
            let before = &before_oid[..7];
            let after = &after_oid[..7];
            match label {
                "Reword" => println!(
                    "Reworded {} → {after} on {branch}: {}",
                    &reword_source_oid.as_deref().unwrap_or(&before_oid)[..7],
                    safe_text(&reword_subject.unwrap_or_default())
                ),
                "Drop" => println!(
                    "Dropped {dropped} {} on {branch} ({before} → {after})",
                    noun(dropped)
                ),
                "Squash" => println!(
                    "Squashed {} commits → 1 on {branch} ({before} → {after})",
                    input - output + 1
                ),
                _ => {
                    let extra = if dropped > 0 {
                        format!(" ({dropped} dropped)")
                    } else {
                        String::new()
                    };
                    println!("Rebased {branch}: {input} commits → {output}{extra}");
                }
            }
            evidence(policy, path, &branch, &pushed_refs, &aligned_children);
            println!("Undo: vwt undo");
        }
        Executed(HaltedConflict {
            step_index,
            total_steps,
            commit_oid,
            step_subject,
            conflict_paths,
            ..
        }) => {
            println!(
                "Rebase halted at step {} of {total_steps} ({} {}): conflict in {}",
                step_index + 1,
                &commit_oid[..7],
                safe_text(&step_subject),
                safe_text(&conflict_paths.join(", "))
            );
            println!(
                "Resolve: vwt conflicts resolve {} … · then: vwt rebase --continue · or: vwt rebase --abort",
                safe_text(&conflict_paths[0])
            );
        }
        Executed(HaltedEdit {
            step_index,
            total_steps,
            commit_oid,
            step_subject,
            ..
        }) => {
            println!(
                "Rebase halted for edit at step {} of {total_steps} ({} {})",
                step_index + 1,
                &commit_oid[..7],
                safe_text(&step_subject)
            );
            println!("Amend your changes · then: vwt rebase --continue · or: vwt rebase --abort");
        }
    }
    Ok(())
}

pub(super) fn reword(path: &Path, c: RewordArgs, p: DisplayPolicy) -> WtResult<()> {
    render(
        path,
        "Reword",
        reword_commit(path, &c.commit, &c.message, c.allow_pushed, c.dry_run)
            .map_err(|e| refusal(path, p, "reword", e))?,
        p,
    )
}
pub(super) fn drop_cli(path: &Path, c: DropArgs, p: DisplayPolicy) -> WtResult<()> {
    render(
        path,
        "Drop",
        drop_commits(path, &c.commits, c.allow_pushed, c.dry_run)
            .map_err(|e| refusal(path, p, "drop", e))?,
        p,
    )
}
pub(super) fn squash_commits_cli(path: &Path, c: SquashArgs, p: DisplayPolicy) -> WtResult<()> {
    render(
        path,
        "Squash",
        squash_commits(
            path,
            &c.commits,
            c.message.as_deref(),
            c.allow_pushed,
            c.dry_run,
        )
        .map_err(|e| refusal(path, p, "squash", e))?,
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
    rebase(path, c, p).map_err(|e| refusal(path, p, "rebase", e))
}
fn rebase(path: &Path, c: RebaseArgs, p: DisplayPolicy) -> WtResult<()> {
    use RewritePlanOutcome::*;
    let result = if c.r#continue {
        Executed(continue_interactive_rebase(path)?)
    } else if c.abort || c.recover {
        let status = if c.abort {
            abort_interactive_rebase(path)?;
            "Rebase aborted"
        } else if let Some(v) = recover_interactive_rebase(path)? {
            return render(path, "Rebase", Executed(v), p);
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
    render(path, "Rebase", result, p)
}

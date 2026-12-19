#![deny(unsafe_code)]
//! Cache-only and repository-independent entry points precede recovery.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::*;
use crate::cli::{HooksSubcommand, StatuslineFormat, TrashSubcommand};
use crate::recover::{Verdict, resolve as recover};

pub(super) fn resolve(
    args: &WtCli,
    env: &WtEnv,
    policy: DisplayPolicy,
) -> WtResult<Option<PathBuf>> {
    let cwd = || match &args.chdir {
        Some(d) if d.is_absolute() => Some(d.clone()),
        other => std::env::current_dir()
            .ok()
            .or_else(|| env.repo_root_hint.clone())
            .map(|p| other.as_ref().map_or_else(|| p.clone(), |d| p.join(d))),
    };
    match &args.command {
        WtCommand::Statusline(c) => {
            let fmt = match (policy, c.format) {
                (DisplayPolicy::Json, _) => StatuslineFormat::Json,
                (DisplayPolicy::Plain | DisplayPolicy::Ascii, StatuslineFormat::Ansi) => {
                    StatuslineFormat::Plain
                }
                (_, fmt) => fmt,
            };
            if policy != DisplayPolicy::Quiet {
                println!(
                    "{}",
                    crate::list::statusline(&cwd().unwrap_or_default(), fmt)
                );
            }
        }
        WtCommand::Shell(crate::cli::ShellArgs {
            action: crate::cli::ShellSubcommand::Init(c),
        })
        | WtCommand::ShellInit(c) => print!(
            "{}",
            crate::shell::shell_init_with_bin(c.shell, &c.cmd, &c.bin)?
        ),
        WtCommand::Shell(c) => {
            crate::shell::configure(&c.action, env, policy)?;
            if args.json {
                print_json(&serde_json::json!({"ok":true}))?;
            }
        }
        WtCommand::Internal(c) => match &c.action {
            InternalSubcommand::Complete { shell, index, argv } => print!(
                "{}",
                crate::shell::complete(cwd().as_deref(), *shell, *index, argv)
            ),
            InternalSubcommand::RunPipeline { digest } => {
                crate::hooks::run_pipeline(io::stdin().lock(), digest)?
            }
            InternalSubcommand::DrainTrash { .. } => return Ok(Some(PathBuf::new())),
        },
        command => {
            // Tell recovery which inspect commands can safely continue after a shell move.
            let class = match command {
                WtCommand::Eval(_)
                | WtCommand::Hooks(crate::cli::HooksArgs {
                    action:
                        HooksSubcommand::Status { .. }
                        | HooksSubcommand::Logs { .. }
                        | HooksSubcommand::Approved { .. },
                })
                | WtCommand::Trash(crate::cli::TrashArgs {
                    action: TrashSubcommand::Status,
                })
                | WtCommand::Approvals(crate::cli::ApprovalsArgs {
                    action: ApprovalsSubcommand::List { .. },
                }) => &WtCommand::Recover,
                _ => command,
            };
            return match recover(
                args.chdir.as_deref(),
                env,
                None,
                class,
                policy == DisplayPolicy::Json,
            )? {
                Verdict::Ready(p) | Verdict::Recovered(p) => Ok(Some(p)),
                Verdict::RecoverAndStop(p) => Err(WtError::InvalidInput {
                    field: "cwd".into(),
                    reason: format!(
                        "recovered to {}; command not run. Review destination and retry",
                        safe_text(&p.display().to_string())
                    ),
                }),
            };
        }
    }
    Ok(None)
}

pub(super) fn resolve_readonly_cwd(args: &WtCli) -> WtResult<PathBuf> {
    let p = match &args.chdir {
        Some(d) if d.is_absolute() => d.clone(),
        d => std::env::current_dir()
            .map_err(|e| WtError::io(".", e))?
            .join(d.as_deref().unwrap_or(Path::new(""))),
    };
    if !std::fs::metadata(&p)
        .map_err(|e| WtError::io(&p, e))?
        .is_dir()
    {
        return Err(commands::invalid("not a directory"));
    }
    Ok(p)
}
/// Print the current checkout without opening the family store or reserving slots.
/// ```
/// use vibe_wt::cli::print_bare_tty_summary;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn print_bare_tty_summary(chdir: Option<&Path>, env: &WtEnv) -> WtResult<()> {
    use crate::ops_inspect::{StatusBranchState as Branch, StatusDirtyState as Dirty};
    crate::git::audit::without_preview_writes(|| {
        let cwd = match chdir {
            Some(d) => d.to_owned(),
            None => std::env::current_dir()
                .or_else(|e| env.repo_root_hint.clone().ok_or(e))
                .map_err(|e| WtError::io(".", e))?,
        };
        let s = crate::ops_inspect::run_status(&cwd, env, None)?;
        if let Some(h) = crate::display::human(crate::display::interactive_policy(env)) {
            super::terminal::status(h, &s);
            return Ok(());
        }
        let name = safe_text(s.repo_name.as_deref().unwrap_or("-"));
        if !s.in_repository {
            println!("Not inside a Git repository.");
        } else if let Some(wt) = &s.worktree_path {
            let branch = match &s.branch_state {
                Branch::Attached { branch, .. } => branch.clone(),
                Branch::Detached { head_oid } => format!("detached {head_oid:.8}"),
                Branch::Unborn { branch } => format!("{branch} (unborn)"),
                Branch::None => "(none)".into(),
            };
            let slot = s.slot.map_or_else(|| "-".into(), |n| n.to_string());
            let primary = if s.is_primary { ", primary" } else { "" };
            let dirty = match &s.dirty_state {
                Dirty::Clean => "clean".into(),
                Dirty::Dirty { count, .. } => format!(
                    "{count} uncommitted change{}",
                    if *count == 1 { "" } else { "s" }
                ),
                Dirty::Unknown { .. } => "external filter configured".into(),
            };
            println!("Repository: {name}");
            println!(
                "Worktree:   {} ({}, slot {slot}{primary}, {dirty})",
                safe_text(&wt.display().to_string()),
                safe_text(&branch)
            );
            if s.family_node_id.is_some()
                || s.family_parent_branch.is_some()
                || s.family_children_count > 0
            {
                let parent = s
                    .family_parent_branch
                    .as_ref()
                    .map(|p| format!(", parent {}", safe_text(p)))
                    .unwrap_or_default();
                println!(
                    "Family:     node {}{parent}, {} {}",
                    safe_text(s.family_node_id.as_deref().unwrap_or("-")),
                    s.family_children_count,
                    if s.family_children_count == 1 {
                        "child"
                    } else {
                        "children"
                    }
                );
            }
            super::render_w4::lifecycle(&s);
            if let Some(target) = &s.effective_target {
                let target = safe_text(target);
                if s.integrated_into_target {
                    println!("Target:     integrated into {target}");
                } else {
                    println!(
                        "Target:     +{} / -{} vs {target}",
                        s.ahead_of_target, s.behind_target
                    );
                }
            }
            if let Some(op) = &s.git_operation_in_progress {
                println!("Git op:     {} in progress", safe_text(op));
            }
            if let Some(l) = &s.active_lease {
                let since = crate::display::format_lease_since(l.acquired_at_epoch_secs);
                println!(
                    "Lease:      {} (pid {}, since {})",
                    safe_text(&l.agent),
                    l.pid,
                    safe_text(&since)
                );
            }
            if s.hooks.active_recorded_count > 0 {
                println!("Hooks:      {} running", s.hooks.active_recorded_count);
            }
        } else {
            println!("Repository: {name} (bare)");
        }
        if s.trash.ready_entries > 0 {
            println!(
                "Trash:      {} recoverable folder{}",
                s.trash.ready_entries,
                if s.trash.ready_entries == 1 { "" } else { "s" }
            );
        }
        if let Some(u) = &s.recent_undo {
            println!("Recent undo: {}", safe_text(u));
        }
        println!("Next: {}", safe_text(&s.next_step_hint));
        println!("Tip:  run `vwt switch` to pick a branch, or `vwt --help` for commands.");
        Ok(())
    })
}

//! Command dispatch and human/JSON output rendering for [`crate::cli::WtCli`].

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use std::env;
use std::io::{self, IsTerminal};
use std::path::{Path, PathBuf};

use serde::Serialize;
use vibe_reflink::LinkMode;

use crate::cli::{ApprovalsSubcommand, InternalSubcommand, WtCli, WtCommand};
use crate::display::{DisplayPolicy, State, safe_text};
use crate::env::WtEnv;
use crate::error::{WtError, WtResult};
use crate::ops_inspect::{
    ApprovalsAction, DfReport, ForEachReport, ListReport, run_approvals, run_df, run_for_each,
    run_list,
};
use crate::ops_merge::{MergeOptions, run_merge};
use crate::ops_remove::{PruneOptions, RemoveOptions, parse_duration_secs, run_prune, run_remove};
use crate::ops_switch::{InitOptions, SwitchOptions, run_init, run_switch};
use crate::ops_trash::drain_trash_with_placeholder;
use crate::shell::shell_init;

/// Execute parsed [`WtCli`] arguments using an explicit [`WtEnv`] snapshot.
///
/// ```
/// use clap::Parser;
/// use vibe_wt::cli::{WtCli, run_from_args};
/// use vibe_wt::env::WtEnv;
///
/// let cli = WtCli::try_parse_from(["vwt", "shell-init", "bash"]).unwrap();
/// run_from_args(cli, &WtEnv::empty()).unwrap();
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn run_from_args(args: WtCli, env: &WtEnv) -> WtResult<()> {
    let mut effective_env = env.clone();
    if let Some(cfg_override) = &args.config {
        effective_env.config_path = Some(cfg_override.clone());
    }
    let cwd = resolve_cwd(args.chdir.as_deref())?;
    let policy = DisplayPolicy::detect(&args, env);
    let is_tty = policy.allows_prompt() && io::stdin().is_terminal();

    fn pending(action: &'static str) -> WtError {
        WtError::FeatureUnavailable {
            feature: "not implemented in this build",
            action,
            hint: "omit the new option or use a build with this capability",
        }
    }
    match args.command {
        WtCommand::Switch(ref cmd) if cmd.hooks.requested() => {
            Err(pending("switch hook scheduling"))
        }
        WtCommand::Init(ref cmd) if cmd.hooks.requested() => Err(pending("init hook scheduling")),
        WtCommand::Remove(ref cmd)
            if cmd.kill_holders || cmd.reap || cmd.wait.is_some() || cmd.background =>
        {
            Err(pending("remove holder/reaper controls"))
        }
        WtCommand::Merge(ref cmd) if cmd.background || cmd.wait => {
            Err(pending("merge hook scheduling"))
        }
        WtCommand::Prune(ref cmd) if cmd.background || cmd.wait => {
            Err(pending("prune hook scheduling"))
        }
        WtCommand::List(ref cmd)
            if cmd.limit.is_some()
                || cmd.sort.is_some()
                || cmd.stale.is_some()
                || cmd.only_dirty
                || cmd.only_merged
                || cmd.disk
                || cmd.ci =>
        {
            Err(pending("list scale controls"))
        }
        WtCommand::Shell(_) => Err(pending("shell profile integration")),
        WtCommand::Eval(_) => Err(pending("template evaluation")),
        WtCommand::Hooks(_) => Err(pending("hook ledger")),
        WtCommand::Step(_) => Err(pending("worktree step")),
        WtCommand::Trash(_) => Err(pending("trash ledger")),
        WtCommand::Statusline(_) => Err(pending("cached statusline")),
        WtCommand::Recover => Err(pending("deleted-directory recovery")),
        WtCommand::Init(cmd) => {
            let opts = InitOptions {
                link_mode: cmd.link_mode.map(LinkMode::from),
                from: cmd.from,
                dry_run: cmd.dry_run,
                yes: args.yes,
                is_tty,
            };
            let report = run_init(&cwd, &effective_env, &opts)?;
            if args.json {
                print_json(&report)?;
            } else if policy != DisplayPolicy::Quiet {
                println!(
                    "Initialized {} (branch {}, slot {}, hydrated {} entries{})",
                    safe_text(&report.worktree_path.to_string_lossy()),
                    safe_text(&report.branch),
                    report.slot,
                    report.hydrated_entries.len(),
                    if report.dry_run { ", dry-run" } else { "" }
                );
            }
            Ok(())
        }
        WtCommand::Switch(cmd) => {
            let mut execute = Vec::new();
            if let Some(prog) = cmd.execute {
                execute.push(prog);
                execute.extend(cmd.execute_args);
            }
            let opts = SwitchOptions {
                target: SwitchOptions::require_target(cmd.target)?,
                create: cmd.create,
                base: cmd.base,
                path: cmd.path,
                clobber: cmd.clobber,
                link_mode: cmd.link_mode.map(LinkMode::from),
                no_init: cmd.no_init,
                execute: execute.clone(),
                no_cd: cmd.no_cd,
                yes: args.yes,
                is_tty,
            };
            let report = run_switch(&cwd, &effective_env, &opts)?;
            if args.json {
                print_json(&report)?;
            } else if policy != DisplayPolicy::Quiet {
                println!(
                    "{} {}",
                    if report.created {
                        "Created and switched to"
                    } else {
                        "Switched to"
                    },
                    safe_text(&report.target_path.to_string_lossy())
                );
            }
            if let Some(code) = report.executed_exit_code
                && code != 0
            {
                return Err(WtError::CommandExit {
                    command: execute.first().cloned().unwrap_or_default(),
                    code: Some(code),
                });
            }
            Ok(())
        }
        WtCommand::List(cmd) => {
            let progress = policy.progress("Inspecting worktrees", None);
            let result = run_list(&cwd, &effective_env, cmd.all);
            progress.finish(if result.is_ok() {
                State::Done
            } else {
                State::Failed
            });
            let report = result?;
            if args.json {
                print_json(&report)?;
            } else if policy != DisplayPolicy::Quiet {
                print_list_table(&report);
            }
            Ok(())
        }
        WtCommand::Remove(cmd) => {
            let opts = RemoveOptions {
                target: cmd.target,
                force: cmd.force,
                force_delete: cmd.force_delete,
                keep_branch: cmd.keep_branch,
                foreground: cmd.foreground,
                no_cd: cmd.no_cd,
                yes: args.yes,
                is_tty,
            };
            let report = run_remove(&cwd, &effective_env, &opts)?;
            if args.json {
                print_json(&report)?;
            } else if policy != DisplayPolicy::Quiet {
                println!(
                    "Removed worktree {}",
                    safe_text(&report.worktree_path.to_string_lossy())
                );
            }
            Ok(())
        }
        WtCommand::Prune(cmd) => {
            let min_age_secs = parse_duration_secs(&cmd.min_age)?;
            let opts = PruneOptions {
                dry_run: cmd.dry_run,
                min_age_secs,
                foreground: cmd.foreground,
                yes: args.yes,
                is_tty,
            };
            let report = run_prune(&cwd, &effective_env, &opts)?;
            if args.json {
                print_json(&report)?;
            } else if policy != DisplayPolicy::Quiet {
                println!(
                    "Prune ({}): {} candidate(s), {} skipped, {} orphan slot(s) reclaimed",
                    if report.dry_run { "dry-run" } else { "applied" },
                    report.candidates.len(),
                    report.skipped.len(),
                    report.reclaimed_orphan_slots.len()
                );
            }
            Ok(())
        }
        WtCommand::Merge(cmd) => {
            let opts = MergeOptions {
                target: cmd.target,
                rebase: cmd.rebase,
                squash: cmd.squash,
                message: cmd.message,
                keep: cmd.keep,
                foreground: cmd.foreground,
                yes: args.yes,
                is_tty,
            };
            let report = run_merge(&cwd, &effective_env, &opts)?;
            if args.json {
                print_json(&report)?;
            } else if policy != DisplayPolicy::Quiet {
                println!(
                    "Merged {} -> {} ({} -> {})",
                    safe_text(&report.source_branch),
                    safe_text(&report.target_branch),
                    &report.old_target_oid[..report.old_target_oid.len().min(8)],
                    &report.new_target_oid[..report.new_target_oid.len().min(8)]
                );
            }
            Ok(())
        }
        WtCommand::Df(cmd) => {
            let progress = policy.progress("Measuring worktree disk usage", None);
            let result = run_df(&cwd, &effective_env, cmd.all);
            progress.finish(if result.is_ok() {
                State::Done
            } else {
                State::Failed
            });
            let report = result?;
            if args.json {
                print_json(&report)?;
            } else if policy != DisplayPolicy::Quiet {
                print_df_table(&report);
            }
            Ok(())
        }
        WtCommand::ShellInit(cmd) => {
            let script = shell_init(cmd.shell, &cmd.cmd)?;
            print!("{script}");
            Ok(())
        }
        WtCommand::ForEach(cmd) => {
            let report = run_for_each(&cwd, &effective_env, &cmd.argv)?;
            if args.json {
                print_json(&report)?;
            } else if policy != DisplayPolicy::Quiet {
                print_for_each(&report);
            }
            if let Some(failed) = report.results.iter().find(|r| !r.success) {
                return Err(WtError::CommandExit {
                    command: cmd.argv.first().cloned().unwrap_or_default(),
                    code: failed.exit_code,
                });
            }
            Ok(())
        }
        WtCommand::Approvals(cmd) => {
            let action = match cmd.action {
                ApprovalsSubcommand::List { all } => ApprovalsAction::List { all },
                ApprovalsSubcommand::Add { commands } => ApprovalsAction::Add { commands },
                ApprovalsSubcommand::Clear { all } => ApprovalsAction::Clear { all },
            };
            let report = run_approvals(&cwd, &effective_env, &action)?;
            if args.json {
                print_json(&report)?;
            } else if policy != DisplayPolicy::Quiet {
                println!(
                    "Approvals ({}): {} project(s)",
                    report.action,
                    report.projects.len()
                );
            }
            Ok(())
        }
        WtCommand::Internal(cmd) => match cmd.action {
            InternalSubcommand::Complete { .. } => Err(pending("dynamic completions")),
            InternalSubcommand::RunPipeline { .. } => Err(pending("background hook pipeline")),
            InternalSubcommand::DrainTrash {
                git_common_dir,
                placeholder,
                blocking,
            } => {
                let report = drain_trash_with_placeholder(
                    &git_common_dir,
                    blocking,
                    placeholder.as_deref(),
                )?;
                if args.json {
                    print_json(&report)?;
                }
                Ok(())
            }
        },
    }
}

fn resolve_cwd(chdir: Option<&Path>) -> WtResult<PathBuf> {
    match chdir {
        Some(dir) if dir.is_absolute() => Ok(dir.to_path_buf()),
        Some(dir) => {
            let cur = env::current_dir().map_err(|err| WtError::io(dir, err))?;
            Ok(cur.join(dir))
        }
        None => env::current_dir().map_err(|err| WtError::io(Path::new("."), err)),
    }
}

fn print_json<T: Serialize>(value: &T) -> WtResult<()> {
    let encoded = serde_json::to_string_pretty(value).map_err(|err| WtError::ConfigSerialize {
        path: PathBuf::from("<stdout>"),
        message: err.to_string(),
    })?;
    println!("{encoded}");
    Ok(())
}

fn print_list_table(report: &ListReport) {
    for wt in &report.worktrees {
        let marker = if wt.is_current { "*" } else { " " };
        let branch = wt.branch.as_deref().unwrap_or("(detached)");
        let slot = wt
            .slot
            .as_known()
            .map(|s| format!("slot={s}"))
            .unwrap_or_else(|| "slot=-".to_owned());
        let dirty = if wt.dirty.as_known() == Some(&true) {
            "dirty"
        } else {
            "clean"
        };
        println!(
            "{marker} {:<16} {:<20} {:<8} {:<6} {}",
            safe_text(&wt.repo_name),
            safe_text(branch),
            slot,
            dirty,
            safe_text(&wt.path.to_string_lossy())
        );
    }
}

fn print_df_table(report: &DfReport) {
    for entry in &report.entries {
        let branch = entry.branch.as_deref().unwrap_or("(detached)");
        println!(
            "{:<16} {:<18} apparent={} physical={} saved={} {}",
            safe_text(&entry.repo_name),
            safe_text(branch),
            entry.apparent_bytes,
            entry.physical_bytes,
            entry.cow_saved_bytes,
            safe_text(&entry.worktree_path.to_string_lossy())
        );
    }
}

fn print_for_each(report: &ForEachReport) {
    for r in &report.results {
        let branch = r.branch.as_deref().unwrap_or("(detached)");
        println!(
            "[{}] {} ({})",
            r.exit_code.unwrap_or(-1),
            safe_text(branch),
            safe_text(&r.worktree_path.to_string_lossy())
        );
    }
}

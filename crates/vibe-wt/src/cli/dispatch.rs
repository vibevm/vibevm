#![deny(unsafe_code)]
//! Command dispatch and human/JSON output rendering for [`crate::cli::WtCli`].
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
mod commands;
pub(super) mod preview;
mod render_w1;
mod terminal;
use render_w1::*;
mod render_w2;
mod render_w3;
mod render_w4;
mod selection;
mod startup;
use super::history_ops;
mod verbs;
use crate::cli::{ApprovalsSubcommand, InternalSubcommand, WtCli, WtCommand};
use crate::display::{DisplayPolicy, State, safe_text};
use crate::env::WtEnv;
use crate::error::{WtError, WtResult};
use crate::ops_inspect::{ApprovalsAction, DfReport, ForEachReport, run_approvals, run_df};
use crate::ops_merge::{MergeOptions, run_merge_with_purge};
use crate::ops_remove::{
    PruneOptions, RemovalControls, RemoveOptions, parse_duration_secs, run_prune_observed,
    run_remove_observed, run_remove_with_controls,
};
use crate::ops_switch::{InitOptions, SwitchOptions, run_switch_with_options};
use crate::ops_trash::drain_trash_with_placeholder;
use serde::Serialize;
pub use startup::print_bare_tty_summary;
use std::io::{self, IsTerminal};
use std::path::{Path, PathBuf};
use vibe_reflink::LinkMode;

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
    run(args, env, &HostHooks::default(), None)
}

/// Capabilities and policy provided by an embedding host, never hook consent.
/// ```
/// let hooks = vibe_wt::HostHooks::default();
/// assert!(!hooks.offline && hooks.exec_agent.is_none());
/// ```
#[derive(Default)]
pub struct HostHooks<'a> {
    /// Network transport for review lookup.
    pub transport: Option<&'a dyn crate::forge::HttpTransport>,
    /// Agent launcher for the interactive picker.
    #[allow(clippy::type_complexity)]
    pub exec_agent: Option<&'a dyn Fn(&Path) -> Result<(), WtError>>,
    /// Open the full worktree UI at the selected path after terminal restoration.
    #[allow(clippy::type_complexity)]
    pub open_full: Option<&'a dyn Fn(&Path) -> WtResult<()>>,
    /// Observe actual checkout removals, including children and vanished slots.
    pub on_removed: Option<&'a crate::ops_remove::OnRemoved<'a>>,
    /// Display mode already resolved by the host.
    pub display_override: Option<DisplayPolicy>,
    /// Host policy can forbid network even without the CLI flag.
    pub offline: bool,
}

type ReadyCallback<'a> = dyn Fn(Option<&Path>, Option<&Path>, Option<crate::CliLinkMode>, &serde_json::Value) -> WtResult<()>
    + 'a;

impl HostHooks<'_> {
    /// Dispatch with host project hydration after successful init or creation, including picker creates.
    /// The callback owns output for init/create. An absent destination is a preview or an existing tree: do not hydrate it.
    /// This additive method keeps existing `HostHooks` literals and standalone output unchanged.
    /// ```
    /// use clap::Parser;
    /// use vibe_wt::{HostHooks, WtCli, WtEnv};
    /// let cli = WtCli::try_parse_from(["vwt", "statusline"])?;
    /// let code = HostHooks::default().run_with_ready(cli, &WtEnv::empty(), &|_,_,_,_| Ok(()))?;
    /// assert_eq!(code, 0);
    /// # Ok::<(),Box<dyn std::error::Error>>(())
    /// ```
    #[allow(clippy::type_complexity)]
    pub fn run_with_ready(
        &self,
        args: WtCli,
        env: &WtEnv,
        ready: &ReadyCallback<'_>,
    ) -> WtResult<i32> {
        commands::exit_status(run(args, env, self, Some(ready)))
    }
}

/// Dispatch using explicit host capabilities; return the selected command's exit code.
/// ```
/// use clap::Parser;
/// use vibe_wt::{HostHooks, WtCli, WtEnv, run_from_args_with_host};
/// let cli = WtCli::try_parse_from(["vwt", "statusline"])?;
/// assert_eq!(run_from_args_with_host(cli,&WtEnv::empty(),&HostHooks::default())?,0);
/// # Ok::<(),Box<dyn std::error::Error>>(())
/// ```
pub fn run_from_args_with_host(args: WtCli, env: &WtEnv, host: &HostHooks<'_>) -> WtResult<i32> {
    commands::exit_status(run(args, env, host, None))
}
fn run(
    mut args: WtCli,
    env: &WtEnv,
    host: &HostHooks<'_>,
    ready: Option<&ReadyCallback<'_>>,
) -> WtResult<()> {
    let mut effective_env = env.clone();
    if let Some(cfg) = &args.config {
        effective_env.config_path = Some(cfg.clone());
    }
    let policy = host
        .display_override
        .unwrap_or_else(|| DisplayPolicy::detect(&args, env));
    args.json = policy == DisplayPolicy::Json;
    args.offline |= host.offline || env.offline;
    effective_env.offline = args.offline;
    let schedule = match &args.command {
        WtCommand::Init(c) => c.hooks.schedule(),
        WtCommand::Switch(c) => c.hooks.schedule(),
        WtCommand::Merge(c) => c.hooks.schedule(),
        _ => None,
    };
    let quiet_hooks = matches!(policy, DisplayPolicy::Json | DisplayPolicy::Quiet);
    if let WtCommand::Blame(c) = &args.command {
        return super::blame::run(&startup::resolve_readonly_cwd(&args)?, c, policy);
    }
    if let WtCommand::Accept(c) = &args.command
        && c.dry_run
    {
        let cwd = startup::resolve_readonly_cwd(&args)?;
        return super::accept::run(&cwd, c, args.config.as_deref(), args.plain, policy);
    }
    if preview::is_preview_command(&args.command) {
        if !matches!(args.command, WtCommand::Doctor(_)) {
            args.offline = true;
            effective_env.offline = true;
        }
        return crate::hooks::with_scheduling(schedule, quiet_hooks, || {
            crate::git::audit::without_preview_writes(|| {
                let cwd = startup::resolve_readonly_cwd(&args)?;
                preview::dispatch_dry_run(
                    args.command,
                    args.yes,
                    args.verbose,
                    &cwd,
                    &effective_env,
                    policy,
                    ready,
                )
            })
        });
    }
    let Some(cwd) = startup::resolve(&args, &effective_env, policy)? else {
        return Ok(());
    };
    crate::hooks::with_scheduling(schedule, quiet_hooks, || {
        dispatch(args, &effective_env, host, policy, cwd, ready)
    })
}
fn dispatch(
    args: WtCli,
    effective_env: &WtEnv,
    host: &HostHooks<'_>,
    policy: DisplayPolicy,
    cwd: PathBuf,
    ready: Option<&ReadyCallback<'_>>,
) -> WtResult<()> {
    let is_tty = policy.allows_prompt() && io::stdin().is_terminal();
    let footer = !args.plain && !matches!(policy, DisplayPolicy::Json | DisplayPolicy::Quiet);
    commands::initialize(&cwd, effective_env, &args.command)?;
    match args.command {
        WtCommand::History(c) => super::local_history::run(&cwd, effective_env, c, policy),
        WtCommand::Log(c) => super::log_tag::log(&cwd, c, policy),
        WtCommand::Tag(c) => super::log_tag::tag(&cwd, c, policy),
        WtCommand::Shelf(c) => super::shelf_conflicts::shelf(&cwd, c, policy),
        WtCommand::Conflicts(c) => super::shelf_conflicts::conflicts(&cwd, c, policy),
        WtCommand::Blame(c) => super::blame::run(&cwd, &c, policy),
        WtCommand::Accept(c) => {
            super::accept::run(&cwd, &c, args.config.as_deref(), args.plain, policy)
        }
        WtCommand::Stage(c) => super::staging::run(&cwd, c, false, policy),
        WtCommand::Unstage(c) => super::staging::run(&cwd, c, true, policy),
        WtCommand::Commit(c) => super::commit_rollback::commit(&cwd, effective_env, c, policy),
        WtCommand::Rollback(c) => super::commit_rollback::rollback(&cwd, c, policy),
        WtCommand::Copy(a) => super::subtree::run_copy(&cwd, effective_env, a, policy),
        WtCommand::Move(a) => super::subtree::run_move(&cwd, effective_env, a, policy),
        WtCommand::Branch(b) => super::branch::run(&cwd, effective_env, b, policy),
        WtCommand::Changelist(c) => super::changelist::run(&cwd, effective_env, c, policy),
        WtCommand::Switch(c) if c.here || c.in_place.is_some() => {
            let opts = super::branch::options(c, args.yes, is_tty)?;
            let report = crate::run_switch_in_place(&cwd, effective_env, &opts)?;
            if let Some(f) = ready {
                f(Some(&cwd), None, None, &report_value(&report)?)?;
            } else {
                super::branch::print_switch(&report, policy)?;
            }
            if let Some(code) = report.executed_exit_code.filter(|c| *c != 0) {
                return Err(WtError::CommandExit {
                    command: opts.execute.first().cloned().unwrap_or_default(),
                    code: Some(code),
                });
            }
            Ok(())
        }
        WtCommand::Sleep(c) => render_w4::sleep(&cwd, effective_env, c, policy),
        WtCommand::Wake(c) => render_w4::wake(&cwd, effective_env, c, policy),
        WtCommand::Resources(c) => render_w4::resources(
            &cwd,
            effective_env,
            c,
            args.yes,
            is_tty,
            args.verbose,
            policy,
        ),
        WtCommand::Syncdb(_) => super::syncdb::run(&cwd, policy),
        WtCommand::Agent(ref cmd) => super::agent_forward::forward(
            &super::agent_forward::global_flags(&args),
            &cmd.args,
            effective_env,
        ),
        WtCommand::Init(cmd) => {
            let opts = InitOptions {
                link_mode: cmd.link_mode.map(LinkMode::from),
                from: if ready.is_some() {
                    cmd.from.map(|p| cwd.join(p))
                } else {
                    cmd.from
                },
                dry_run: cmd.dry_run,
                yes: args.yes,
                is_tty,
            };
            let report = opts.run_with_force(&cwd, effective_env, policy, cmd.force)?;
            if let Some(f) = ready {
                f(
                    report.hydrated_from.as_deref(),
                    (!cmd.dry_run).then_some(report.worktree_path.as_path()),
                    cmd.link_mode,
                    &report_value(&report)?,
                )?;
            } else if args.json {
                print_json(&report)?;
            } else if policy != DisplayPolicy::Quiet {
                println!(
                    "Initialized {} (branch {}, slot {}, hydrated {}{})",
                    safe_text(&report.worktree_path.to_string_lossy()),
                    safe_text(&report.branch),
                    report.slot,
                    crate::display::count_noun(report.hydrated_entries.len(), "entry", "entries"),
                    if report.dry_run { ", dry-run" } else { "" }
                );
            }
            Ok(())
        }
        WtCommand::Switch(mut cmd) => {
            if cmd.child {
                cmd.create = true;
                if cmd.target.is_none() {
                    let repo = crate::RepoContext::discover(&cwd)?;
                    cmd.target = Some(crate::allocate_unique_petname(
                        &repo,
                        &repo.list_worktrees()?,
                        32,
                    )?);
                }
            }
            if cmd.target.is_none()
                && !selection::pick(&cwd, effective_env, policy, host, &mut cmd, args.yes)?
            {
                return Ok(());
            }
            let mut execute = Vec::new();
            if let Some(prog) = cmd.execute {
                execute.push(prog);
                execute.extend(cmd.execute_args);
            }
            let opts = SwitchOptions {
                target: SwitchOptions::require_target(cmd.target)?,
                until: cmd.until,
                create: cmd.create,
                require_new_branch: cmd.child,
                child: cmd.child,
                no_stash: cmd.no_stash,
                defer_family_publish: cmd.child && ready.is_some() && !cmd.no_init,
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
            let owned_runtime =
                selection::build_runtime(args.offline, effective_env, host.transport.is_some())?;
            let report = run_switch_with_options(
                &cwd,
                effective_env,
                &opts,
                &owned_runtime.as_switch_runtime(policy, host),
            )?;
            if let Some(f) = ready.filter(|_| cmd.create && !cmd.no_init) {
                let source = if report.created {
                    crate::RepoContext::discover(&cwd)?.worktree_root
                } else {
                    None
                };
                f(
                    source.as_deref(),
                    report.created.then_some(report.target_path.as_path()),
                    cmd.link_mode,
                    &report_value(&report)?,
                )?;
            } else if args.json {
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
            if policy != DisplayPolicy::Quiet {
                crate::ops_switch::resources::maybe_auto_prune_after_cli_command(
                    &cwd,
                    effective_env,
                    policy,
                    Some(&report.target_path),
                    &[],
                )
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
        WtCommand::Family(cmd) => super::family::run(&cwd, effective_env, cmd, policy, args.plain),
        WtCommand::Doctor(_) => commands::doctor(&cwd, effective_env, policy),
        WtCommand::List(cmd) => commands::list(&cwd, effective_env, &cmd, policy),
        WtCommand::Remove(cmd) => {
            let opts = RemoveOptions {
                apply: cmd.apply,
                reparent: cmd.reparent,
                recursive: cmd.recursive,
                target: cmd.target,
                force: cmd.force,
                force_delete: cmd.force_delete,
                keep_branch: cmd.keep_branch,
                foreground: cmd.foreground,
                no_cd: cmd.no_cd,
                yes: args.yes,
                is_tty,
            };
            let controls = (cmd.reap || cmd.kill_holders || cmd.wait.is_some() || cmd.strict_locks)
                .then(|| -> WtResult<_> {
                    Ok(RemovalControls {
                        strict_locks: cmd.strict_locks,
                        reap: cmd.reap,
                        kill_holders: cmd.kill_holders,
                        wait: commands::wait(cmd.wait.as_deref())?,
                    })
                })
                .transpose()?;
            let report = run_remove_with_controls(
                &cwd,
                effective_env,
                &opts,
                controls,
                cmd.purge_now,
                cmd.confirm_kill,
                host.on_removed,
            )?;
            if args.json {
                print_json(&report)?;
            } else if policy != DisplayPolicy::Quiet {
                if let Some(h) = crate::display::human(policy) {
                    render_w1::removed(h, &report, footer)
                } else {
                    print_remove_human(&report, footer)
                }
            }
            Ok(())
        }
        WtCommand::Prune(cmd) => commands::prune_command(
            &cwd,
            effective_env,
            cmd,
            args.yes,
            is_tty,
            policy,
            footer,
            host.on_removed,
        ),
        WtCommand::Merge(cmd) => {
            crate::ops_merge::target_resolve::validate_branch_merge_cli_flags(
                cmd.branch.as_deref(),
                cmd.rebase,
                cmd.squash,
                cmd.message.as_deref(),
                &cmd.carry,
                cmd.purge_now,
            )?;
            let opts = MergeOptions {
                carry_paths: cmd.carry,
                group_id: None,
                expected_target_oid: None,
                target: cmd.target.or(cmd.named_target),
                rebase: cmd.rebase,
                squash: cmd.squash,
                message: cmd.message,
                keep: cmd.keep,
                foreground: cmd.hooks.is_foreground(),
                yes: args.yes,
                is_tty,
            };
            let report = if let Some(branch) = cmd.branch {
                crate::ops_merge::run_merge_branch(
                    &cwd,
                    effective_env,
                    &crate::ops_merge::MergeBranchOptions {
                        source_branch: branch,
                        target: opts.target.clone(),
                        expected_target_oid: None,
                        keep_branch: opts.keep,
                        group_id: None,
                        yes: args.yes,
                        is_tty,
                    },
                )?
            } else {
                run_merge_with_purge(&cwd, effective_env, &opts, cmd.purge_now)?
            };
            if policy != DisplayPolicy::Quiet {
                crate::ops_switch::resources::maybe_auto_prune_after_cli_command(
                    &cwd,
                    effective_env,
                    policy,
                    report.target_worktree_synced.as_deref(),
                    &[&report.target_branch, &report.source_branch],
                )
            }
            if args.json {
                print_json(&report)?;
            } else if policy != DisplayPolicy::Quiet {
                print_merge_human(&report, footer, policy);
            }
            Ok(())
        }
        WtCommand::Df(cmd) => {
            let progress = policy.progress("Measuring worktree disk usage", None);
            let result = run_df(&cwd, effective_env, cmd.all);
            progress.finish(if result.is_ok() {
                State::Done
            } else {
                State::Failed
            });
            let report = result?;
            if args.json {
                print_json(&report)?;
            } else if policy != DisplayPolicy::Quiet {
                if let Some(h) = crate::display::human(policy) {
                    terminal::df(h, &report)
                } else {
                    print_df_table(&report);
                }
            }
            Ok(())
        }
        WtCommand::ForEach(cmd) => {
            let report = crate::ops_inspect::run_for_each_with_capture(
                &cwd,
                effective_env,
                &cmd.argv,
                args.json,
                cmd.capture_output,
            )?;
            if args.json {
                print_json(&report)?;
            } else if policy != DisplayPolicy::Quiet {
                render_w2::print_for_each_human(&report, cmd.capture_output);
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
            let report = run_approvals(&cwd, effective_env, &action)?;
            render_w2::print_approvals_report(&report, policy)
        }
        WtCommand::Shell(_) | WtCommand::ShellInit(_) | WtCommand::Statusline(_) => {
            unreachable!("handled before recovery")
        }
        WtCommand::Recover => commands::output_path(&cwd, policy),
        WtCommand::Hooks(c) => {
            commands::hooks(&cwd, effective_env, &c.action, args.yes, is_tty, policy)
        }
        WtCommand::Eval(c) => commands::eval(&cwd, effective_env, &c, policy),
        WtCommand::Step(c) => commands::step(&cwd, effective_env, &c.action, policy, args.offline),
        WtCommand::Diff(c) => verbs::diff(&cwd, effective_env, c, policy),
        WtCommand::CherryPick(c) => history_ops::cherry_pick(&cwd, c, policy),
        WtCommand::Revert(c) => history_ops::revert(&cwd, c, policy),
        WtCommand::Fetch(c) => crate::cli::remote::fetch(&cwd, c, effective_env.offline, policy),
        WtCommand::Pull(c) => crate::cli::remote::pull(&cwd, c, effective_env.offline, policy),
        WtCommand::Push(c) => crate::cli::remote::push(&cwd, c, effective_env.offline, policy),
        WtCommand::Reset(c) => history_ops::reset(&cwd, c, policy),
        WtCommand::Reword(c) => history_ops::reword(&cwd, c, policy),
        WtCommand::Drop(c) => history_ops::drop_cli(&cwd, c, policy),
        WtCommand::Squash(c) if !c.commits.is_empty() => {
            history_ops::squash_commits_cli(&cwd, c, policy)
        }
        WtCommand::Rebase(c) if c.interactive || c.r#continue || c.abort || c.recover => {
            history_ops::interactive(&cwd, c, policy)
        }
        WtCommand::Squash(c) => verbs::squash(&cwd, effective_env, c, policy, footer),
        WtCommand::Rebase(c) => verbs::rebase(&cwd, effective_env, c, policy, footer),
        WtCommand::Advance(c) => verbs::advance(&cwd, effective_env, c, policy, footer),
        WtCommand::Publish(c) => verbs::publish(&cwd, effective_env, c, policy, args.offline),
        WtCommand::Swap(c) => verbs::swap(&cwd, effective_env, c, policy, footer),
        WtCommand::Status(c) => verbs::status(&cwd, effective_env, c, policy),
        WtCommand::Undo(c) => verbs::undo(&cwd, effective_env, c, (args.yes, is_tty), policy),
        WtCommand::Relocate(c) => verbs::relocate(&cwd, effective_env, c, policy),
        WtCommand::Trash(c) => commands::trash(&cwd, effective_env, &c.action, policy),
        WtCommand::Internal(cmd) => match cmd.action {
            InternalSubcommand::Complete { .. } | InternalSubcommand::RunPipeline { .. } => {
                unreachable!("handled before recovery")
            }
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

fn report_value(report: &impl Serialize) -> WtResult<serde_json::Value> {
    serde_json::to_value(report).map_err(|err| WtError::ConfigSerialize {
        path: "<stdout>".into(),
        message: err.to_string(),
    })
}

pub(super) fn print_json<T: Serialize>(value: &T) -> WtResult<()> {
    let encoded = serde_json::to_string_pretty(value).map_err(|err| WtError::ConfigSerialize {
        path: PathBuf::from("<stdout>"),
        message: err.to_string(),
    })?;
    println!("{encoded}");
    Ok(())
}

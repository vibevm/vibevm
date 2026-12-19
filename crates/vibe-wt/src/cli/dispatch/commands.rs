#![deny(unsafe_code)]
//! Command-specific adapters; mutation and verification stay in the domain handlers.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::*;
use crate::cli::{EvalArgs, HooksSubcommand, ListArgs, StepSubcommand, TrashSubcommand};
use crate::{RepoContext, ResolvedConfig, ops_relocate};
use serde_json::{Value, json};
use std::time::Duration;

pub(super) fn prune_command(
    cwd: &Path,
    env: &WtEnv,
    c: crate::cli::PruneArgs,
    yes: bool,
    is_tty: bool,
    policy: DisplayPolicy,
    footer: bool,
    on_removed: Option<&crate::ops_remove::OnRemoved>,
) -> WtResult<()> {
    let opts = PruneOptions {
        dry_run: c.dry_run,
        min_age_secs: parse_duration_secs(&c.min_age)?,
        foreground: c.foreground,
        yes,
        is_tty,
    };
    if !c.branches {
        let report = run_prune_observed(cwd, env, &opts, on_removed)?;
        return render_w4::prune(&report, env, policy, footer);
    }
    let branches = crate::run_prune_branches(
        cwd,
        env,
        &crate::PruneBranchesOptions {
            dry_run: opts.dry_run,
            min_age_secs: opts.min_age_secs,
        },
    )?;
    let report = run_prune_observed(cwd, env, &opts, on_removed)?;
    render_w4::prune_with_branches(&report, &branches, env, policy, footer)
}

fn initialize_inspection(repo: &RepoContext) -> WtResult<()> {
    match crate::family::ensure_initialized(&repo.git_common_dir) {
        Ok(_) => Ok(()),
        Err(e) if crate::family::is_readonly_fs_error(&e) => {
            eprintln!("vwt: family store is read-only; showing live Git inventory");
            // Do not conceal a malformed legacy snapshot behind a lock-open error.
            crate::family::FamilyStore::new(&repo.git_common_dir).read()?;
            Ok(())
        }
        Err(e) => Err(e),
    }
}
pub(super) fn initialize(cwd: &Path, env: &WtEnv, command: &WtCommand) -> WtResult<()> {
    if matches!(command, WtCommand::Undo(_)) {
        crate::family::FamilyStore::new(&RepoContext::discover(cwd)?.git_common_dir).read()?;
    }
    let all = match command {
        WtCommand::List(c) => Some(c.all),
        _ => None,
    };
    if let Some(all) = all {
        for repo in crate::ops_inspect::resolve_target_repos(cwd, env, all)? {
            initialize_inspection(&repo)?;
        }
        return Ok(());
    }
    let needed = match command {
        WtCommand::Step(c) => !match &c.action {
            StepSubcommand::Diff { dry_run, .. }
            | StepSubcommand::Rebase { dry_run, .. }
            | StepSubcommand::Squash { dry_run, .. }
            | StepSubcommand::Promote { dry_run, .. }
            | StepSubcommand::Relocate { dry_run, .. } => *dry_run,
            StepSubcommand::Push(c) | StepSubcommand::Publish(c) => c.dry_run,
        },
        WtCommand::Trash(c) => !matches!(
            c.action,
            TrashSubcommand::Empty { dry_run: true, .. }
                | TrashSubcommand::Restore { dry_run: true, .. }
        ),
        WtCommand::Squash(c) => !c.dry_run,
        WtCommand::Rebase(c) => !c.dry_run,
        WtCommand::Advance(c) => !c.dry_run,
        WtCommand::Publish(c) => !c.dry_run,
        WtCommand::Swap(c) => !c.dry_run,
        WtCommand::Relocate(c) => !c.dry_run,
        WtCommand::Fetch(_)
        | WtCommand::Pull(_)
        | WtCommand::Push(_)
        | WtCommand::Shelf(_)
        | WtCommand::Conflicts(_)
        | WtCommand::Branch(_)
        | WtCommand::Changelist(_)
        | WtCommand::Status(_)
        | WtCommand::Undo(_)
        | WtCommand::Resources(_)
        | WtCommand::Sleep(_)
        | WtCommand::Wake(_)
        | WtCommand::Switch(_) => false,
        WtCommand::Prune(c) => !c.dry_run,
        WtCommand::Merge(c) => !c.dry_run,
        // Removal must complete read-only preflight before initializing the store.
        WtCommand::Remove(_) => false,
        WtCommand::Hooks(c) => matches!(
            c.action,
            HooksSubcommand::Status { .. }
                | HooksSubcommand::Logs { .. }
                | HooksSubcommand::Cancel { .. }
        ),
        WtCommand::Eval(_) | WtCommand::ForEach(_) => true,
        // Switch, family and syncdb initialize inside their validated handlers.
        _ => false,
    };
    if needed {
        crate::family::ensure_initialized(&RepoContext::discover(cwd)?.git_common_dir)?;
    }
    Ok(())
}

pub(super) fn invalid(reason: &str) -> WtError {
    WtError::InvalidInput {
        field: "vwt".into(),
        reason: reason.into(),
    }
}
pub(super) fn wait(s: Option<&str>) -> WtResult<Duration> {
    Ok(Duration::from_secs(
        s.map(parse_duration_secs).transpose()?.unwrap_or(0),
    ))
}
fn output(report: Value, policy: DisplayPolicy) -> WtResult<()> {
    if policy != DisplayPolicy::Quiet {
        print_json(&report)?;
    }
    Ok(())
}
pub(super) fn output_path(p: &Path, policy: DisplayPolicy) -> WtResult<()> {
    match policy {
        DisplayPolicy::Quiet => (),
        DisplayPolicy::Json => return print_json(&json!({"cwd":p})),
        _ => println!("{}", safe_text(&p.display().to_string())),
    };
    Ok(())
}
pub(super) fn config(repo: &RepoContext, env: &WtEnv) -> WtResult<ResolvedConfig> {
    ResolvedConfig::load(
        repo,
        repo.worktree_root.as_deref(),
        env,
        &Default::default(),
    )
}
pub(super) fn eval(cwd: &Path, env: &WtEnv, c: &EvalArgs, p: DisplayPolicy) -> WtResult<()> {
    let repo = RepoContext::discover(cwd)?;
    let text = crate::template::eval_repository_template(
        c,
        &repo,
        cwd,
        &config(&repo, env)?,
        &Value::Null,
    )?;
    match p {
        DisplayPolicy::Json => print_json(&json!({"rendered":text})),
        DisplayPolicy::Quiet => Ok(()),
        _ => {
            println!("{}", safe_text(&text));
            Ok(())
        }
    }
}
pub(super) fn trash(
    cwd: &Path,
    env: &WtEnv,
    c: &TrashSubcommand,
    p: DisplayPolicy,
) -> WtResult<()> {
    use crate::ops_trash::*;
    use render_w2::*;
    let common = RepoContext::discover(cwd)?.git_common_dir;
    match c {
        TrashSubcommand::Status => show(&trash_status(&common)?, p, |v| {
            if let Some(h) = crate::display::human(p) {
                super::terminal::trash(h, v)
            } else {
                print_trash_status_human(v)
            }
        }),
        TrashSubcommand::Empty { wait, dry_run } => show(
            &trash_empty(&common, *wait, *dry_run)?,
            p,
            print_trash_empty_human,
        ),
        TrashSubcommand::Restore { id, dry_run } => show(
            &trash_restore(cwd, env, id.as_deref(), *dry_run)?,
            p,
            print_trash_restore_human,
        ),
    }
}
pub(super) fn hooks(
    cwd: &Path,
    env: &WtEnv,
    c: &HooksSubcommand,
    yes: bool,
    is_tty: bool,
    p: DisplayPolicy,
) -> WtResult<()> {
    use crate::hooks::*;
    use crate::ops_inspect::{run_approvals_with_consent, run_revoke_approvals};
    use render_w2::*;
    let resolve = |repo: &RepoContext, id: &Option<String>, cancel| match id {
        Some(id) => Ok(id.clone()),
        None => resolve_worktree_run_id(
            &repo.git_common_dir,
            repo.worktree_root.as_deref().ok_or_else(|| {
                invalid("cannot infer hook run outside a checked-out worktree; pass <RUN_ID>")
            })?,
            cancel,
        ),
    };
    match c {
        HooksSubcommand::Approved { all } => print_approvals_report(
            &run_approvals(cwd, env, &ApprovalsAction::List { all: *all })?,
            p,
        ),
        HooksSubcommand::Approve { commands } => print_approvals_report(
            &run_approvals_with_consent(
                cwd,
                env,
                &ApprovalsAction::Add {
                    commands: commands.clone(),
                },
                yes,
                is_tty,
                true,
            )?,
            p,
        ),
        HooksSubcommand::Revoke { commands, all } => {
            print_approvals_report(&run_revoke_approvals(cwd, env, commands, *all)?, p)
        }
        HooksSubcommand::Status { run_id, wait } => {
            let repo = RepoContext::discover(cwd)?;
            let common = &repo.git_common_dir;
            let status = if *wait {
                let id = resolve(&repo, run_id, false)?;
                hook_logs(common, &id, true, io::sink())?;
                hook_status(common, Some(&id))?
            } else {
                hook_status(common, run_id.as_deref())?
            };
            show(&status, p, |v| {
                if let Some(h) = crate::display::human(p) {
                    super::terminal::hooks(h, v)
                } else {
                    print_hooks_status_human(v)
                }
            })
        }
        HooksSubcommand::Logs { run_id, follow } => {
            let repo = RepoContext::discover(cwd)?;
            let common = &repo.git_common_dir;
            let run_id = &resolve(&repo, run_id, false)?;
            match p {
                DisplayPolicy::Json => {
                    let mut buf = Vec::new();
                    hook_logs(&common, run_id, *follow, &mut buf)?;
                    print_json(&json!({"run_id":run_id,"logs":String::from_utf8_lossy(&buf)}))
                }
                DisplayPolicy::Quiet => hook_logs(&common, run_id, *follow, io::sink()),
                _ => hook_logs(&common, run_id, *follow, io::stdout().lock()),
            }
        }
        HooksSubcommand::Cancel { run_id } => {
            let repo = RepoContext::discover(cwd)?;
            let id = resolve(&repo, run_id, true)?;
            cancel_hook(&repo.git_common_dir, &id)?;
            show(&json!({"run_id":id,"cancel_requested":true}), p, |_| {
                println!("Cancellation requested for {}", safe_text(&id))
            })
        }
    }
}

fn selected(repo: &RepoContext, cwd: &Path, target: Option<&str>) -> WtResult<PathBuf> {
    let Some(t) = target else {
        return repo
            .worktree_root
            .clone()
            .ok_or_else(|| invalid("name a linked worktree"));
    };
    let path = crate::git::canonicalize_with_parents(&cwd.join(t));
    repo.list_worktrees()?
        .into_iter()
        .find(|r| r.branch.as_deref() == Some(t) || r.path == path)
        .map(|r| r.path)
        .ok_or_else(|| invalid("select a registered worktree branch or path"))
}
pub(super) struct CopyProgress(pub(super) crate::display::ProgressRow);
impl vibe_reflink::ProgressSink for CopyProgress {
    fn update(&self, p: vibe_reflink::CopyProgress) {
        self.0.set_position(p.copied_bytes_written);
    }
}
pub(super) fn step(
    cwd: &Path,
    env: &WtEnv,
    c: &StepSubcommand,
    p: DisplayPolicy,
    offline: bool,
) -> WtResult<()> {
    let value = match c {
        StepSubcommand::Promote {
            branch,
            dry_run,
            wait: w,
            strict_locks,
        } => {
            let mut r = RepoContext::discover(cwd)?;
            r.lock_scope = crate::lock_guard::ScanScope::for_strict(*strict_locks);
            let linked = selected(&r, cwd, branch.as_deref())?;
            crate::ops_promote::promote(&r, &r.repo_root, &linked, *dry_run, wait(w.as_deref())?)?
        }
        StepSubcommand::Relocate {
            worktree,
            to,
            reapply_template,
            dry_run,
            wait: w,
            strict_locks,
            force,
            ownership_released,
        } => {
            let mut r = RepoContext::discover(cwd)?;
            r.lock_scope = crate::lock_guard::ScanScope::for_strict(*strict_locks);
            // An unfinished move may already have changed the registration. Let the
            // journal validate an explicit original absolute path on resume.
            let source = match worktree.as_deref().map(Path::new) {
                Some(path) if path.is_absolute() => path.to_path_buf(),
                _ => selected(&r, cwd, worktree.as_deref())?,
            };
            let dest = match to {
                Some(d) => cwd.join(d),
                None if *reapply_template => {
                    ops_relocate::template_destination(&r, &source, &config(&r, env)?)?
                }
                None => return Err(invalid("specify --to <path> or --reapply-template")),
            };
            let owner = if env.orca_handle_present {
                ops_relocate::Ownership::Managed
            } else if *ownership_released {
                ops_relocate::Ownership::AttestedRelease
            } else {
                ops_relocate::Ownership::Released
            };
            let progress = CopyProgress(p.progress("Verifying relocation", None));
            let result = ops_relocate::relocate(
                &r,
                &source,
                &dest,
                owner,
                *dry_run,
                *force,
                wait(w.as_deref())?,
                Some(&progress),
            );
            progress.0.finish(if result.is_ok() {
                State::Done
            } else {
                State::Failed
            });
            result?
        }
        StepSubcommand::Publish(_) if offline => {
            return Err(invalid("offline: remote publication is disabled"));
        }
        StepSubcommand::Push(c) if c.remote.is_some() && offline => {
            return Err(invalid("offline: remote publication is disabled"));
        }
        _ => crate::step::run(cwd, c, p)?,
    };
    if let StepSubcommand::Promote {
        branch, dry_run, ..
    } = c
        && let Some(mut h) = crate::display::human(p)
    {
        h.finish(
            &format!(
                "{} {} to the primary worktree.",
                if *dry_run {
                    "Would promote"
                } else {
                    "Promoted"
                },
                branch.as_deref().unwrap_or("the linked branch")
            ),
            !*dry_run && value["undo_id"].is_string(),
        );
        return Ok(());
    }
    output(value, p)
}
pub(super) fn doctor(cwd: &Path, env: &WtEnv, policy: DisplayPolicy) -> WtResult<()> {
    let report = crate::ops_inspect::run_doctor(cwd, env)?;
    match policy {
        DisplayPolicy::Json => print_json(&report)?,
        DisplayPolicy::Quiet => (),
        _ => {
            if let Some(h) = crate::display::human(policy) {
                report.terminal(h)
            } else {
                print!("{}", report.human())
            }
        }
    }
    Ok(())
}

pub(super) fn list(cwd: &Path, env: &WtEnv, c: &ListArgs, p: DisplayPolicy) -> WtResult<()> {
    let printer = crate::display::human(p);
    let progress = if printer.is_some() {
        DisplayPolicy::Quiet
    } else {
        p
    };
    let report = crate::list::progressive_list(cwd, env, c, progress, None)?;
    if let Some(h) = printer {
        super::terminal::list(h, &report);
        return Ok(());
    }
    for row in report["worktrees"].as_array().into_iter().flatten() {
        if !matches!(p, DisplayPolicy::Json | DisplayPolicy::Quiet) {
            let text = |key: &str| safe_text(row[key].as_str().unwrap_or("-"));
            println!(
                "{} {:<16} {:<20} slot={} {:<6} {}{}{}{}",
                if row["is_current"] == true { "*" } else { " " },
                text("repo_name"),
                text("branch"),
                row["slot"]
                    .as_u64()
                    .map(|n| n.to_string())
                    .unwrap_or_else(|| "-".into()),
                match row["dirty"].as_bool() {
                    Some(true) => "dirty",
                    Some(false) => "clean",
                    None => "unknown",
                },
                format!(
                    "{} lifetime={}{}{}",
                    text("path"),
                    text("lifetime_policy"),
                    if row["lifetime_expired"] == true {
                        " [expired]"
                    } else {
                        ""
                    },
                    if row["sleeping"] == true {
                        " [sleeping]"
                    } else {
                        ""
                    }
                ),
                row["hook"]
                    .as_str()
                    .map(|s| format!(" hook={}", safe_text(s)))
                    .unwrap_or_default(),
                row.get("ci")
                    .map(|_| format!(" ci={}", text("ci")))
                    .unwrap_or_default(),
                row.get("disk")
                    .map(|d| format!(" disk={d}"))
                    .unwrap_or_default()
            );
        }
    }
    if p == DisplayPolicy::Json {
        print_json(&report)?
    }
    Ok(())
}

pub(super) fn exit_status(result: WtResult<()>) -> WtResult<i32> {
    match result {
        Ok(()) => Ok(0),
        Err(WtError::CommandExit { code, .. }) => Ok(code.unwrap_or(1)),
        Err(e) => Err(e),
    }
}

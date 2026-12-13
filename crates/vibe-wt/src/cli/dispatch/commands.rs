//! Command-specific adapters; mutation and verification stay in the domain handlers.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::*;
use crate::cli::{EvalArgs, HooksSubcommand, ListArgs, StepSubcommand, TrashSubcommand};
use crate::{RepoContext, ResolvedConfig, ops_relocate};
use serde_json::{Value, json};
use std::time::Duration;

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
    let all = match command {
        WtCommand::Df(c) => Some(c.all),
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
        WtCommand::Trash(c) => !matches!(c.action, TrashSubcommand::Empty { dry_run: true, .. }),
        WtCommand::Prune(c) => !c.dry_run,
        WtCommand::Merge(c) => !c.dry_run,
        WtCommand::Remove(c) => !c.dry_run,
        WtCommand::Doctor(_) | WtCommand::Eval(_) | WtCommand::Hooks(_) | WtCommand::ForEach(_) => {
            true
        }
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
fn config(repo: &RepoContext, env: &WtEnv) -> WtResult<ResolvedConfig> {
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
pub(super) fn trash(cwd: &Path, c: &TrashSubcommand, p: DisplayPolicy) -> WtResult<()> {
    let common = RepoContext::discover(cwd)?.git_common_dir;
    output(
        match c {
            TrashSubcommand::Status => crate::ops_trash::trash_status(&common)?,
            TrashSubcommand::Empty { wait, dry_run } => {
                crate::ops_trash::trash_empty(&common, *wait, *dry_run)?
            }
        },
        p,
    )
}
pub(super) fn hooks(cwd: &Path, c: &HooksSubcommand, p: DisplayPolicy) -> WtResult<()> {
    use crate::hooks::*;
    let repo = RepoContext::discover(cwd)?;
    let common = repo.git_common_dir;
    let resolved_id = match c {
        HooksSubcommand::Logs { run_id, .. } | HooksSubcommand::Cancel { run_id } => match run_id {
            Some(id) => id.clone(),
            None => {
                let wt = repo.worktree_root.as_deref().ok_or_else(|| {
                    invalid("cannot infer hook run outside a checked-out worktree; pass <RUN_ID>")
                })?;
                resolve_worktree_run_id(&common, wt, matches!(c, HooksSubcommand::Cancel { .. }))?
            }
        },
        HooksSubcommand::Status { .. } => String::new(),
    };
    let run_id = &resolved_id;
    match c {
        HooksSubcommand::Status { run_id, wait } => {
            if *wait {
                let id = run_id
                    .as_deref()
                    .ok_or_else(|| invalid("supply a run id with hooks status --wait"))?;
                hook_logs(&common, id, true, io::sink())?;
            }
            output(hook_status(&common, run_id.as_deref())?, p)
        }
        HooksSubcommand::Logs { follow, .. } => match p {
            DisplayPolicy::Json => {
                let mut buf = Vec::new();
                hook_logs(&common, run_id, *follow, &mut buf)?;
                print_json(&json!({"run_id":run_id,"logs":String::from_utf8_lossy(&buf)}))
            }
            DisplayPolicy::Quiet => hook_logs(&common, run_id, *follow, io::sink()),
            _ => hook_logs(&common, run_id, *follow, io::stdout().lock()),
        },
        HooksSubcommand::Cancel { .. } => {
            cancel_hook(&common, run_id)?;
            output(json!({"run_id":run_id,"cancel_requested":true}), p)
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
struct CopyProgress(crate::display::ProgressRow);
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
    if let Some(text) = value["diff"].as_str()
        && !matches!(p, DisplayPolicy::Quiet | DisplayPolicy::Json)
    {
        for line in text.lines() {
            println!("{}", safe_text(line));
        }
        Ok(())
    } else {
        output(value, p)
    }
}
pub(super) fn doctor(cwd: &Path, env: &WtEnv, policy: DisplayPolicy) -> WtResult<()> {
    let report = crate::ops_inspect::run_doctor(cwd, env)?;
    match policy {
        DisplayPolicy::Json => print_json(&report)?,
        DisplayPolicy::Quiet => (),
        _ => print!("{}", report.human()),
    }
    Ok(())
}

pub(super) fn list(cwd: &Path, env: &WtEnv, c: &ListArgs, p: DisplayPolicy) -> WtResult<()> {
    let report = crate::list::progressive_list(cwd, env, c, p, None)?;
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
                text("path"),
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

pub(super) fn is_preview_command(cmd: &WtCommand) -> bool {
    match cmd {
        WtCommand::Merge(c) => c.dry_run,
        WtCommand::Switch(c) => c.dry_run,
        WtCommand::Remove(c) => c.dry_run,
        WtCommand::Step(c) => matches!(
            &c.action,
            StepSubcommand::Promote { dry_run: true, .. }
                | StepSubcommand::Relocate { dry_run: true, .. }
        ),
        _ => false,
    }
}
pub(super) fn dispatch_dry_run(
    command: WtCommand,
    yes: bool,
    cwd: &Path,
    env: &WtEnv,
    policy: DisplayPolicy,
) -> WtResult<()> {
    use crate::ops_dry_run::*;
    fn show<T: Serialize>(
        policy: DisplayPolicy,
        r: T,
        summary: impl FnOnce(T) -> Vec<String>,
    ) -> WtResult<()> {
        match policy {
            DisplayPolicy::Json => print_json(&r),
            DisplayPolicy::Quiet => Ok(()),
            _ => {
                for line in summary(r) {
                    println!("{}", safe_text(&line));
                }
                Ok(())
            }
        }
    }
    match command {
        WtCommand::Step(c) => step(cwd, env, &c.action, policy, true),
        WtCommand::Switch(c) => {
            let opts = SwitchOptions {
                target: c.target.unwrap_or_default(),
                create: c.create || c.child,
                require_new_branch: c.child,
                child: c.child,
                no_stash: c.no_stash,
                base: c.base,
                path: c.path,
                clobber: c.clobber,
                link_mode: c.link_mode.map(Into::into),
                no_init: c.no_init,
                execute: c.execute.into_iter().chain(c.execute_args).collect(),
                no_cd: c.no_cd,
                yes,
                ..Default::default()
            };
            let r = preview_switch(cwd, env, &opts)?;
            let verb = if r.would_create_worktree {
                "create and switch"
            } else {
                "switch"
            };
            show(policy, r, |r| {
                vec![format!("Would {verb} to {}", r.target_path.display())]
            })
        }
        WtCommand::Remove(c) => {
            let opts = RemoveOptions {
                reparent: c.reparent,
                recursive: c.recursive,
                target: c.target,
                force: c.force,
                force_delete: c.force_delete,
                keep_branch: c.keep_branch,
                foreground: c.foreground,
                no_cd: c.no_cd,
                yes,
                is_tty: false,
            };
            let controls = RemovalControls {
                strict_locks: c.strict_locks,
                reap: c.reap,
                kill_holders: c.kill_holders,
                wait: wait(c.wait.as_deref())?,
            };
            let controls = (c.reap || c.kill_holders || c.wait.is_some() || c.strict_locks)
                .then_some(controls);
            let r = preview_remove_with_purge(cwd, env, &opts, controls, c.purge_now)?;
            show(policy, r, |r| format_remove_dry_run_human(&r))
        }
        WtCommand::Merge(c) => {
            let opts = MergeOptions {
                target: c.target.or(c.named_target),
                rebase: c.rebase,
                squash: c.squash,
                message: c.message,
                keep: c.keep,
                yes,
                ..Default::default()
            };
            let r = preview_merge_with_purge(cwd, env, &opts, c.purge_now)?;
            show(policy, r, |r| format_merge_dry_run_human(&r))
        }
        _ => unreachable!(),
    }
}

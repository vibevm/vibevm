#![deny(unsafe_code)]
//! Read-only dispatch before startup can write repository metadata.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::*;
use crate::cli::{
    ConflictsArgs, ConflictsSubcommand, ShelfArgs, ShelfSubcommand, StepSubcommand, TrashSubcommand,
};
use crate::shelf::{ShelfManifest, ShelfStore};
use std::fs;

pub(super) fn is_preview_command(cmd: &WtCommand) -> bool {
    match cmd {
        WtCommand::Log(_) => true,
        WtCommand::Tag(c) => c.is_preview(),
        WtCommand::Shelf(c) => c.is_preview(),
        WtCommand::Conflicts(c) => c.is_preview(),
        WtCommand::Commit(c) => c.dry_run,
        WtCommand::Rollback(c) => c.dry_run,
        WtCommand::Branch(b) => b.is_preview(),
        WtCommand::Changelist(c) => matches!(c.action, crate::cli::ChangelistSubcommand::List),
        WtCommand::Copy(a) => a.dry_run,
        WtCommand::Move(a) => a.dry_run,
        WtCommand::Trash(c) => matches!(
            c.action,
            TrashSubcommand::Empty { dry_run: true, .. }
                | TrashSubcommand::Restore { dry_run: true, .. }
        ),
        WtCommand::Diff(c) => c.dry_run,
        WtCommand::Squash(c) => c.dry_run,
        WtCommand::CherryPick(c) => c.dry_run,
        WtCommand::Revert(c) => c.dry_run,
        WtCommand::Fetch(c) => c.dry_run,
        WtCommand::Pull(c) => c.dry_run,
        WtCommand::Push(c) => c.dry_run,
        WtCommand::Reset(c) => c.dry_run,
        WtCommand::Reword(c) => c.dry_run,
        WtCommand::Drop(c) => c.dry_run,
        WtCommand::Rebase(c) => c.dry_run && !c.r#continue && !c.abort && !c.recover,
        WtCommand::Advance(c) => c.dry_run,
        WtCommand::Publish(c) => c.dry_run,
        WtCommand::Swap(c) => c.dry_run,
        WtCommand::Relocate(c) => c.dry_run,
        WtCommand::Df(_) | WtCommand::Doctor(_) => true,
        WtCommand::Status(c) => c.until.is_none(),
        WtCommand::Init(c) => c.dry_run,
        WtCommand::Sleep(c) => c.dry_run,
        WtCommand::Prune(c) => c.dry_run,
        WtCommand::Resources(c) => {
            matches!(
                c.action,
                crate::cli::ResourcesSubcommand::Status { .. }
                    | crate::cli::ResourcesSubcommand::Recreate { dry_run: true, .. }
            )
        }
        WtCommand::Undo(c) => c.dry_run || c.list,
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
    verbose: bool,
    cwd: &Path,
    env: &WtEnv,
    policy: DisplayPolicy,
    ready: Option<&ReadyCallback<'_>>,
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
        WtCommand::Log(c) => crate::cli::log_tag::log(cwd, c, policy),
        WtCommand::Tag(c) => crate::cli::log_tag::tag(cwd, c, policy),
        WtCommand::Shelf(c) => crate::cli::shelf_conflicts::shelf(cwd, c, policy),
        WtCommand::Conflicts(c) => crate::cli::shelf_conflicts::conflicts(cwd, c, policy),
        WtCommand::Commit(c) => crate::cli::commit_rollback::commit(cwd, env, c, policy),
        WtCommand::Rollback(c) => crate::cli::commit_rollback::rollback(cwd, c, policy),
        WtCommand::Branch(b) => crate::cli::branch::run(cwd, env, b, policy),
        WtCommand::Changelist(c) => crate::cli::changelist::run(cwd, env, c, policy),
        WtCommand::Copy(a) => crate::cli::subtree::run_copy(cwd, env, a, policy),
        WtCommand::Move(a) => crate::cli::subtree::run_move(cwd, env, a, policy),
        WtCommand::Switch(c) if c.here || c.in_place.is_some() => {
            let r = crate::preview_switch_in_place(
                cwd,
                env,
                &crate::cli::branch::options(c, yes, false)?,
            )?;
            if let Some(f) = ready {
                f(Some(cwd), None, None, &report_value(&r)?)
            } else {
                crate::cli::branch::print_preview(&r, policy)
            }
        }
        WtCommand::Init(c) => render_w4::init_preview(cwd, env, c, yes, policy, ready),
        WtCommand::Sleep(c) => render_w4::sleep(cwd, env, c, policy),
        WtCommand::Resources(c) => render_w4::resources(cwd, env, c, yes, false, verbose, policy),
        WtCommand::Prune(c) => {
            commands::prune_command(cwd, env, c, yes, false, policy, false, None)
        }
        WtCommand::Diff(c) => verbs::diff(cwd, env, c, policy),
        WtCommand::CherryPick(c) => history_ops::cherry_pick(cwd, c, policy),
        WtCommand::Revert(c) => history_ops::revert(cwd, c, policy),
        WtCommand::Fetch(c) => crate::cli::remote::fetch(cwd, c, env.offline, policy),
        WtCommand::Pull(c) => crate::cli::remote::pull(cwd, c, env.offline, policy),
        WtCommand::Push(c) => crate::cli::remote::push(cwd, c, env.offline, policy),
        WtCommand::Reset(c) => history_ops::reset(cwd, c, policy),
        WtCommand::Reword(c) => history_ops::reword(cwd, c, policy),
        WtCommand::Drop(c) => history_ops::drop_cli(cwd, c, policy),
        WtCommand::Squash(c) if !c.commits.is_empty() => {
            history_ops::squash_commits_cli(cwd, c, policy)
        }
        WtCommand::Rebase(c) if c.interactive || c.r#continue || c.abort || c.recover => {
            history_ops::interactive(cwd, c, policy)
        }
        WtCommand::Squash(c) => verbs::squash(cwd, env, c, policy, false),
        WtCommand::Rebase(c) => verbs::rebase(cwd, env, c, policy, false),
        WtCommand::Advance(c) => verbs::advance(cwd, env, c, policy, false),
        WtCommand::Publish(c) => verbs::publish(cwd, env, c, policy, true),
        WtCommand::Swap(c) => verbs::swap(cwd, env, c, policy, false),
        WtCommand::Doctor(_) => commands::doctor(cwd, env, policy),
        WtCommand::Df(c) => render_w1::run_and_render_df(cwd, env, c.all, policy),
        WtCommand::Status(c) => verbs::status(cwd, env, c, policy),
        WtCommand::Undo(c) => verbs::undo(cwd, env, c, (yes, false), policy),
        WtCommand::Relocate(c) => verbs::relocate(cwd, env, c, policy),
        WtCommand::Trash(c) => commands::trash(cwd, env, &c.action, policy),
        WtCommand::Step(c) => commands::step(cwd, env, &c.action, policy, true),
        WtCommand::Switch(c) => {
            let opts = SwitchOptions {
                target: c.target.unwrap_or_default(),
                until: c.until,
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
                render_w4::planned(&r.planned_resources);
                vec![format!("Would {verb} to {}", r.target_path.display())]
            })
        }
        WtCommand::Remove(c) => {
            let opts = RemoveOptions {
                apply: c.apply,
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
                wait: commands::wait(c.wait.as_deref())?,
            };
            let controls = (c.reap || c.kill_holders || c.wait.is_some() || c.strict_locks)
                .then_some(controls);
            if let Some(plan) = crate::ops_remove::task::preview(cwd, env, &opts, controls)? {
                return show(policy, plan, |p| {
                    vec![format!(
                        "Remove task folder {:?}, retaining branches: --apply {}",
                        p.root, p.plan_hash
                    )]
                });
            }
            let r = preview_remove_with_controls(
                cwd,
                env,
                &opts,
                controls,
                c.purge_now,
                c.confirm_kill,
            )?;
            if let Some(h) = crate::display::human(policy) {
                render_w1::removing(h, &r);
                return Ok(());
            }
            show(policy, r, |r| {
                render_w4::planned(&r.planned_resources);
                format_remove_dry_run_human(&r)
            })
        }
        WtCommand::Merge(c) => {
            if render_w1::print_special_merge_preview(cwd, env, &c, policy)? {
                return Ok(());
            }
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
            show(policy, r, |r| {
                render_w4::planned(&r.planned_resources);
                format_merge_dry_run_human(&r)
            })
        }
        _ => unreachable!(),
    }
}
pub(in crate::cli) fn read_shelves(store: &ShelfStore) -> WtResult<Vec<ShelfManifest>> {
    let dir = store.shelves_dir();
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(WtError::io(&dir, e)),
    };
    let mut shelves = vec![];
    for entry in entries {
        let entry = entry.map_err(|e| WtError::io(&dir, e))?;
        let name = entry.file_name();
        let Some(id) = name.to_str() else { continue };
        if id.starts_with('.')
            || id.len() > 128
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
            || !entry
                .file_type()
                .map_err(|e| WtError::io(entry.path(), e))?
                .is_dir()
        {
            continue;
        }
        shelves.push(store.read_manifest(id)?);
    }
    shelves.sort_by(|a, b| a.shelf_id.cmp(&b.shelf_id));
    Ok(shelves)
}
impl ShelfArgs {
    pub(super) fn is_preview(&self) -> bool {
        use ShelfSubcommand::*;
        match &self.action {
            List { .. } | Show { .. } | StashList | StashShow { .. } => true,
            Save { dry_run, .. }
            | Unshelve { dry_run, .. }
            | Delete { dry_run, .. }
            | StashApply { dry_run, .. }
            | StashDrop { dry_run, .. } => *dry_run,
        }
    }
}
impl ConflictsArgs {
    pub(super) fn is_preview(&self) -> bool {
        use ConflictsSubcommand::*;
        match &self.action {
            List => true,
            Resolve { dry_run, .. } | Continue { dry_run } | Abort { dry_run } => *dry_run,
        }
    }
}

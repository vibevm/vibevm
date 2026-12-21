#![deny(unsafe_code)]
//! Canonical worktree verbs share the domain operations with legacy steps.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
);
use super::{
    commands::{CopyProgress, config, invalid, wait},
    render_w2::*,
    *,
};
use crate::{
    RepoContext,
    cli::{
        AdvanceArgs, DiffArgs, PublishArgs, PushArgs, RebaseArgs, RelocateArgs, SquashArgs,
        StepSubcommand, SwapArgs,
    },
    ops_relocate, resolve_worktree_selector,
};

pub(super) fn diff(cwd: &Path, _: &WtEnv, c: DiffArgs, p: DisplayPolicy) -> WtResult<()> {
    let step = StepSubcommand::Diff {
        target: c.target,
        base: c.base,
        stat: c.stat,
        files: c.files,
        working_tree: c.working_tree,
        committed: c.committed,
        dry_run: c.dry_run,
    };
    show(&crate::step::run(cwd, &step, p)?, p, print_diff)
}
pub(super) fn squash(
    cwd: &Path,
    _: &WtEnv,
    c: SquashArgs,
    p: DisplayPolicy,
    footer: bool,
) -> WtResult<()> {
    let step = StepSubcommand::Squash {
        target: c.target,
        keep_message: c.keep_message,
        message: c.message,
        edit: c.edit,
        dry_run: c.dry_run,
    };
    show(&crate::step::run(cwd, &step, p)?, p, |v| {
        print_squash(v, footer)
    })
}
pub(super) fn rebase(
    cwd: &Path,
    _: &WtEnv,
    c: RebaseArgs,
    p: DisplayPolicy,
    footer: bool,
) -> WtResult<()> {
    let step = StepSubcommand::Rebase {
        target: c.target,
        dry_run: c.dry_run,
    };
    show(&crate::step::run(cwd, &step, p)?, p, |v| {
        print_rebase(v, footer)
    })
}
pub(super) fn advance(
    cwd: &Path,
    env: &WtEnv,
    c: AdvanceArgs,
    p: DisplayPolicy,
    footer: bool,
) -> WtResult<()> {
    let opts = crate::AdvanceOptions {
        target: c.target.or(c.named_target),
        expected_target_oid: None,
    };
    let op = if c.dry_run {
        crate::preview_advance
    } else {
        crate::run_advance
    };
    show(&op(cwd, env, &opts)?, p, |v| print_advance(v, footer))
}
pub(super) fn publish(
    cwd: &Path,
    _: &WtEnv,
    c: PublishArgs,
    p: DisplayPolicy,
    offline: bool,
) -> WtResult<()> {
    if !c.dry_run && offline {
        return Err(invalid("offline: remote publication is disabled"));
    }
    let source = match c.target.as_deref() {
        Some(sel) => resolve_worktree_selector(&RepoContext::discover(cwd)?, cwd, Some(sel))?.path,
        None => cwd.to_path_buf(),
    };
    let step = StepSubcommand::Publish(PushArgs {
        target: None,
        remote: c.remote,
        to: c.to,
        force_with_lease: c.force_with_lease,
        expected_oid: c.expected_oid,
        allow_dirty: c.allow_dirty,
        dry_run: c.dry_run,
    });
    show(&crate::step::run(&source, &step, p)?, p, print_publish)
}
pub(super) fn swap(
    cwd: &Path,
    _: &WtEnv,
    c: SwapArgs,
    p: DisplayPolicy,
    footer: bool,
) -> WtResult<()> {
    let mut r = RepoContext::discover(cwd)?;
    r.lock_scope = crate::lock_guard::ScanScope::for_strict(c.strict_locks);
    let linked = resolve_worktree_selector(&r, cwd, c.target.as_deref())?.path;
    if c.target.is_none() && linked == r.repo_root {
        return Err(invalid("name a linked worktree"));
    }
    let value = crate::ops_promote::promote(
        &r,
        &r.repo_root,
        &linked,
        c.dry_run,
        wait(c.wait_holders.as_deref())?,
    )?;
    show(&value, p, |v| print_swap(v, c.dry_run, footer))
}
pub(super) fn relocate(cwd: &Path, env: &WtEnv, c: RelocateArgs, p: DisplayPolicy) -> WtResult<()> {
    let mut r = RepoContext::discover(cwd)?;
    r.lock_scope = crate::lock_guard::ScanScope::for_strict(c.strict_locks);
    let source = match resolve_worktree_selector(&r, cwd, c.worktree.as_deref()) {
        Ok(w) => w.path,
        Err(e @ WtError::WorktreeNotFound { .. }) => c
            .worktree
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .ok_or(e)?,
        Err(e) => return Err(e),
    };
    let dest = match c.to {
        Some(d) => cwd.join(d),
        None if c.reapply_template => {
            ops_relocate::template_destination(&r, &source, &config(&r, env)?)?
        }
        None => return Err(invalid("specify --to <path> or --reapply-template")),
    };
    let owner = if env.orca_handle_present {
        ops_relocate::Ownership::Managed
    } else if c.ownership_released {
        ops_relocate::Ownership::AttestedRelease
    } else {
        ops_relocate::Ownership::Released
    };
    let duration = wait(c.wait_holders.as_deref())?;
    let progress = CopyProgress(p.progress("Verifying relocation", None));
    let result = ops_relocate::relocate(
        &r,
        &source,
        &dest,
        owner,
        c.dry_run,
        false,
        duration,
        Some(&progress),
    );
    progress.0.finish(if result.is_ok() {
        State::Done
    } else {
        State::Failed
    });
    show(&result?, p, |v| print_relocate(v, c.dry_run))
}

pub(super) fn status(
    cwd: &Path,
    env: &WtEnv,
    c: crate::cli::StatusArgs,
    p: DisplayPolicy,
) -> WtResult<()> {
    let report = if let Some(u) = c.until {
        crate::ops_inspect::run_status_set_until(cwd, env, c.target.as_deref(), &u)?
    } else {
        crate::run_status(cwd, env, c.target.as_deref())?
    };
    if p == DisplayPolicy::Json
        && let Some(root) = &report.worktree_path
        && root.is_dir()
    {
        return crate::git::audit::without_preview_writes(|| {
            let repo = crate::RepoContext::discover(root)?;
            let tree = crate::git_client::ChangeTree::inspect(&repo, root)?;
            let live = crate::git_client::live::Live::inspect(&repo, root, &tree)?;
            let mut output = super::report_value(&report)?;
            output["generation"] = serde_json::json!(live.view.revision);
            let files = live.files(&tree);
            // Preserve the byte-stable clean status response.
            if !files.is_empty() {
                output["changelist_generation"] = output["generation"].clone();
            }
            output["files"] = serde_json::json!(files);
            super::print_json(&output)
        });
    }
    show(&report, p, |r| {
        if let Some(h) = crate::display::human(p) {
            super::terminal::status(h, r)
        } else {
            render_w3::print_status_human(r)
        }
    })
}
pub(super) fn undo(
    cwd: &Path,
    env: &WtEnv,
    c: crate::cli::UndoArgs,
    consent: (bool, bool),
    p: DisplayPolicy,
) -> WtResult<()> {
    show(
        &crate::ops_undo::cli_undo(
            cwd,
            env,
            &crate::UndoOptions {
                op_id: c.id,
                list: c.list,
                dry_run: c.dry_run,
            },
            consent,
        )?,
        p,
        |r| {
            if let Some(h) = crate::display::human(p) {
                super::terminal::undo(h, r)
            } else {
                render_w3::print_undo_human(r)
            }
        },
    )
}

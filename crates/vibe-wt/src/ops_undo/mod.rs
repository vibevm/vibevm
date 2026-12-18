#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
);
mod branch_verbs;
mod checkouts;
mod git_client;
mod subtree;
pub(crate) mod subtree_own;
pub use subtree::SubtreeUndoFailpoint;
mod switch_in_place;
use crate::ops_journal::branch_payload::*;
mod remove_merge;
use crate::{
    git::audit::without_preview_writes,
    ops_journal::{JournalVerb::*, *},
    ops_promote::journal,
    ops_trash::TrashRestoreFailpoint,
    *,
};
pub(crate) use checkouts::verify_payload;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    time::Duration,
};
type Paths = BTreeSet<PathBuf>;
/// ```
/// let _=vibe_wt::UndoOptions::default();
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
#[derive(Debug, Clone, Default)]
pub struct UndoOptions {
    pub op_id: Option<String>,
    pub list: bool,
    pub dry_run: bool,
}
/// ```
/// let _=vibe_wt::UndoMergeFailpoints::default();
/// ```
#[doc(hidden)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
#[derive(Debug, Clone, Copy, Default)]
pub struct UndoMergeFailpoints {
    pub trash: TrashRestoreFailpoint,
    pub fail_compensate_target: bool,
    pub stop_between_kept_cas_and_sync: bool,
    pub stop_stamped_before_done: bool,
}
/// ```
/// use vibe_wt::UndoListItem;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
#[derive(Debug, Serialize)]
pub struct UndoListItem {
    pub number: usize,
    pub age_secs: u64,
    pub age_human: String,
    pub op_id: String,
    pub verb: JournalVerb,
    pub summary: String,
    pub undoable: bool,
    pub undone_at_ms: Option<u64>,
    pub non_undoable_reason: Option<String>,
}
/// ```
/// use vibe_wt::UndoReport;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
#[derive(Debug, Default, Serialize)]
pub struct UndoReport {
    #[serde(default)]
    pub planned_resources: Vec<hooks::resources::PlannedResourceCommand>,
    pub list_mode: bool,
    pub dry_run: bool,
    pub op_id: Option<String>,
    pub summary: String,
    pub entries: Vec<UndoListItem>,
    pub expired_trash_paths: Vec<PathBuf>,
    pub restored_branches: Vec<String>,
}
/// ```
/// let _=vibe_wt::run_undo;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn run_undo(cwd: &Path, env: &WtEnv, opts: &UndoOptions) -> WtResult<UndoReport> {
    run_undo_with_merge_failpoints(cwd, env, opts, Default::default())
}
/// ```
/// let _=vibe_wt::run_undo_with_failpoint;
/// ```
#[doc(hidden)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn run_undo_with_failpoint(
    cwd: &Path,
    env: &WtEnv,
    opts: &UndoOptions,
    fp: TrashRestoreFailpoint,
) -> WtResult<UndoReport> {
    run_undo_with_merge_failpoints(
        cwd,
        env,
        opts,
        UndoMergeFailpoints {
            trash: fp,
            ..Default::default()
        },
    )
}
/// ```
/// let _=vibe_wt::run_undo_with_merge_failpoints;
/// ```
#[doc(hidden)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn run_undo_with_merge_failpoints(
    cwd: &Path,
    env: &WtEnv,
    opts: &UndoOptions,
    fps: UndoMergeFailpoints,
) -> WtResult<UndoReport> {
    run(
        cwd,
        env,
        opts,
        fps,
        |_| Ok(()),
        (false, false),
        Default::default(),
    )
}
/// ```
/// let _=vibe_wt::run_undo_with_swap_phase_hook::<fn(&str)->vibe_wt::WtResult<()>>;
/// ```
#[doc(hidden)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn run_undo_with_swap_phase_hook<F: FnMut(&str) -> WtResult<()>>(
    cwd: &Path,
    env: &WtEnv,
    opts: &UndoOptions,
    on_phase: F,
) -> WtResult<UndoReport> {
    run(
        cwd,
        env,
        opts,
        Default::default(),
        on_phase,
        (false, false),
        Default::default(),
    )
}
fn err(reason: impl ToString) -> WtError {
    WtError::InvalidInput {
        field: "undo".into(),
        reason: reason.to_string(),
    }
}
fn need<T: ?Sized>(v: Option<&T>) -> WtResult<&T> {
    v.ok_or_else(|| err("incomplete journal entry"))
}
fn select_target_entry(c: &Path, id: Option<&str>) -> WtResult<JournalEntry> {
    if read_pending_interactive_rebase_gc_guard_readonly(c)?.is_some()
        || read_pending_history_op_gc_guard_readonly(c)?.is_some()
        || read_pending_pull_op_gc_guard_readonly(c)?.is_some()
    {
        return Err(err(
            "finish interactive rebase or history operation before undo",
        ));
    }
    if read_pending_subtree_own_gc_guard_readonly(c)?.is_some() {
        return Err(err(
            "finish own replay with --continue or --abort before undo",
        ));
    }
    if let Some(b) = read_pending_branch_op_readonly(c)? {
        return Err(err(format!(
            "unfinished branch operation `{}`; re-run `{}` to finish recovery before running `vwt undo`",
            b.op_id,
            b.recovery_command()
        )));
    }
    let in_place = read_pending_in_place_readonly(c)?;
    if let Some(m) = in_place
        .as_ref()
        .filter(|m| m.kind == PendingInPlaceKind::Forward)
    {
        return Err(err(format!(
            "unfinished in-place switch; re-run `{}` to finish or recover it before running `vwt undo`",
            m.recovery_command()
        )));
    }
    let swap = read_pending_promote_readonly(c)?.and_then(|p| p.undo_of_op_id);
    let merge = writers::read_pending_merge_undo_readonly(c)?;
    let subtree = read_pending_subtree_undo_readonly(c)?;
    let reset = read_reset_undo(c)?;
    let ids: BTreeSet<_> = swap
        .iter()
        .chain(reset.iter().map(|m| &m.op_id))
        .chain(merge.iter())
        .chain(subtree.iter().map(|m| &m.op_id))
        .chain(in_place.iter().map(|m| &m.op_id))
        .cloned()
        .collect();
    if ids.len() > 1 {
        return Err(err("multiple pending undo recovery markers exist"));
    }
    let rows = list_entries(c)?;
    let id = match id {
        Some(raw) if raw.starts_with('#') || raw.bytes().all(|c| c.is_ascii_digit()) => {
            let i = raw
                .strip_prefix('#')
                .unwrap_or(raw)
                .parse::<usize>()
                .ok()
                .and_then(|n| rows.len().checked_sub(n))
                .and_then(|i| rows.get(i))
                .ok_or_else(|| err("invalid undo number"))?;
            Some(i.op_id.as_str())
        }
        v => v,
    };
    let pending = ids.into_iter().next();
    if let Some(p) = &pending
        && id.is_some_and(|id| id != p)
    {
        return Err(err(format!("finish vwt undo {p} first")));
    }
    let e = rows
        .iter()
        .rev()
        .find(|e| {
            pending
                .as_deref()
                .or(id)
                .map_or(e.undoable && e.undone_at_ms.is_none(), |i| i == e.op_id)
        })
        .ok_or_else(|| {
            err(rows
                .last()
                .and_then(|e| e.non_undoable_reason.as_deref())
                .unwrap_or("no matching undoable operation"))
        })?;
    if let Other(v) = &e.verb {
        return Err(err(format!(
            "operation verb `{v}` requires a newer vwt version"
        )));
    }
    if !e.undoable || matches!(e.verb, Publish | Relocate) {
        return Err(err(e
            .non_undoable_reason
            .as_deref()
            .unwrap_or("not undoable")));
    }
    if pending.is_none() && e.undone_at_ms.is_some() {
        return Err(err("already undone"));
    }
    Ok(e.clone())
}
fn lock_paths(repo: &RepoContext, e: &JournalEntry) -> WtResult<Paths> {
    let mut paths: Paths = e
        .worktree_path
        .iter()
        .chain(&e.target_worktree_path)
        .chain(e.removed_nodes.iter().map(|n| &n.worktree_path))
        .map(|p| canonicalize_with_parents(p))
        .collect();
    let mut names: Vec<&str> = match &e.branch_payload {
        Some(
            BranchUndoPayload::Create { branch, .. } | BranchUndoPayload::Delete { branch, .. },
        ) => vec![branch],
        Some(BranchUndoPayload::Rename {
            old_branch,
            new_branch,
            ..
        }) => vec![old_branch, new_branch],
        Some(BranchUndoPayload::Metadata {
            branch_full_ref, ..
        }) => vec![family::display_branch_name(branch_full_ref)],
        Some(BranchUndoPayload::SwitchInPlace {
            worktree_path,
            old_branch,
            new_branch,
            ..
        }) => {
            paths.insert(canonicalize_with_parents(worktree_path));
            old_branch
                .iter()
                .chain(std::iter::once(new_branch))
                .map(String::as_str)
                .collect()
        }
        None => vec![],
    };
    if let Some(payload) = &e.subtree_payload {
        let affected: Vec<_> = match payload {
            SubtreeUndoPayload::Copy { copied, .. } => copied
                .iter()
                .map(|b| (&b.branch, &b.worktree_path))
                .collect(),
            SubtreeUndoPayload::Move { moved_branches, .. } => moved_branches
                .iter()
                .map(|b| (&b.branch, &b.worktree_path))
                .collect(),
        };
        for (b, p) in affected {
            names.push(b.as_str());
            paths.extend(p.iter().map(|p| canonicalize_with_parents(p)));
        }
    }
    for w in repo.list_worktrees()? {
        if w.branch.is_some()
            && (w.branch.as_deref().is_some_and(|b| names.contains(&b))
                || w.branch == e.branch
                || w.branch == e.target_branch
                || e.removed_nodes.iter().any(|n| w.branch == n.branch))
        {
            paths.insert(canonicalize_with_parents(&w.path));
        }
    }
    Ok(paths)
}
fn stamp(c: &Path, l: &JournalLockGuard, e: &JournalEntry) -> WtResult<()> {
    mark_entry_undone_locked(c, l, &e.op_id, chrono::Utc::now().timestamp_millis() as u64)
}
fn run(
    cwd: &Path,
    env: &WtEnv,
    o: &UndoOptions,
    fps: UndoMergeFailpoints,
    hook: impl FnMut(&str) -> WtResult<()>,
    consent: (bool, bool),
    subtree_fp: SubtreeUndoFailpoint,
) -> WtResult<UndoReport> {
    let mut env = env.clone();
    env.offline = true;
    let go = || {
        let repo = RepoContext::discover(cwd)?;
        family::FamilyStore::new(&repo.git_common_dir).read()?;
        let c = &repo.git_common_dir;
        let mut r = UndoReport {
            list_mode: o.list,
            dry_run: o.dry_run,
            ..Default::default()
        };
        if o.list {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64;
            r.entries = list_entries(c)?
                .into_iter()
                .rev()
                .enumerate()
                .map(|(i, e)| {
                    let age_secs = now.saturating_sub(e.created_at_ms) / 1000;
                    UndoListItem {
                        number: i + 1,
                        age_secs,
                        age_human: age(age_secs),
                        op_id: e.op_id,
                        verb: e.verb,
                        summary: e.summary,
                        undoable: e.undoable,
                        undone_at_ms: e.undone_at_ms,
                        non_undoable_reason: e.non_undoable_reason,
                    }
                })
                .collect();
            return Ok(r);
        }
        let select = || select_target_entry(c, o.op_id.as_deref());
        let e = select()?;
        r.op_id = Some(e.op_id.clone());
        r.summary = e.summary.clone();
        if e.verb == Swap {
            ops_promote::promote_for_undo_with_hook(&repo, &e, o.dry_run, Duration::ZERO, hook)?;
            return Ok(r);
        }
        let paths = lock_paths(&repo, &e)?;
        let mut leases = vec![];
        let remedy = "wait for worktree release";
        for p in &paths {
            if o.dry_run {
                lease::ensure_unleased_strict_readonly(c, p, remedy)?
            } else {
                leases.push(lease::acquire_mutation_lease_guard(c, p, remedy)?);
            }
        }
        let _exchange = (!o.dry_run && matches!(e.verb, Remove | Merge))
            .then(|| journal::lease(c))
            .transpose()?;
        let lock = (!o.dry_run).then(|| acquire_journal_lock(c)).transpose()?;
        if select()? != e || lock_paths(&repo, &e)? != paths {
            return Err(err("operation changed during lock acquisition"));
        }
        let mut ups = vec![];
        if matches!(
            e.verb,
            BranchCreate | BranchRename | BranchDelete | BranchSetTarget | BranchAdopt
        ) {
            branch_verbs::undo(&repo, &env, &paths, &e, lock.as_ref(), o.dry_run, &mut r)?;
        } else if e.verb == SwitchInPlace {
            switch_in_place::undo(&repo, &env, &paths, &e, lock.as_ref(), o.dry_run, &mut r)?;
        } else if matches!(e.verb, Remove | Merge) {
            remove_merge::restore(
                &repo,
                &env,
                &e,
                &paths,
                lock.as_ref(),
                fps,
                &mut r,
                consent,
                &mut ups,
            )?;
        } else if matches!(e.verb, SubtreeCopy | SubtreeMove) {
            subtree::undo_subtree(&repo, &paths, &e, lock.as_ref(), o.dry_run, subtree_fp)?;
        } else if matches!(
            e.verb,
            Commit
                | Amend
                | Rollback
                | TagCreate
                | TagDelete
                | CherryPick
                | Revert
                | Pull
                | Reset
                | StashDrop
        ) {
            self::git_client::undo_git_client(&repo, &paths, &e, lock.as_ref(), o.dry_run)?;
        } else {
            checkouts::rewind(&repo, &paths, &e, o.dry_run)?;
        }
        if !matches!(
            e.verb,
            Merge
                | Reset
                | BranchCreate
                | BranchRename
                | BranchDelete
                | BranchSetTarget
                | BranchAdopt
                | SwitchInPlace
                | SubtreeCopy
                | SubtreeMove
        ) && let Some(l) = &lock
        {
            stamp(c, l, &e)?
        }
        drop(lock);
        drop(_exchange);
        let mut failures = vec![];
        for (ctx, plan) in ups {
            if let Err(e) = plan.run_up(&ctx, true) {
                failures.push(format!(
                    "{e}; run vwt -C {} init",
                    crate::ops_inspect::quote_arg_str(&ctx.worktree_path.to_string_lossy())
                ))
            }
        }
        drop(leases);
        if !failures.is_empty() {
            return Err(err(failures.join("\n")));
        }
        Ok(r)
    };
    if o.dry_run || o.list {
        without_preview_writes(go)
    } else {
        go()
    }
}
pub(crate) fn sync_tree(repo: &RepoContext, p: &Path, old: &str, new: &str) -> WtResult<()> {
    subtree_own::capture_undo(repo, p, None);
    repo.git_checked(
        p,
        &[
            "-c",
            "submodule.recurse=false",
            "read-tree",
            "-m",
            "-u",
            old,
            new,
        ],
    )?;
    Ok(())
}
pub(crate) fn rolled_back(
    repo: &RepoContext,
    alloc: &SlotAllocator,
    src: &Path,
    slot: Option<u32>,
    b: Option<&str>,
    pre: Option<&str>,
) -> WtResult<bool> {
    use ops_merge::resolve_ref_commit;
    use std::fs;
    Ok(
        (matches!(fs::symlink_metadata(src),Err(e) if e.kind()==std::io::ErrorKind::NotFound)
            || (ops_trash::dir_identity_nofollow(src).is_ok()
                && fs::read_dir(src)
                    .map_err(|e| WtError::io(src, e))?
                    .next()
                    .is_none()))
            && !repo
                .list_worktrees()?
                .iter()
                .any(|w| canonicalize_with_parents(&w.path) == canonicalize_with_parents(src))
            && slot.is_none_or(|s| {
                alloc
                    .can_claim_exact_slot_with_lease_ownership(repo, src, s, true)
                    .is_ok()
            })
            && match b {
                Some(b) => resolve_ref_commit(repo, &format!("refs/heads/{b}"))?.as_deref() == pre,
                None => true,
            },
    )
}
pub(crate) fn cli_undo(
    cwd: &Path,
    env: &WtEnv,
    opts: &UndoOptions,
    consent: (bool, bool),
) -> WtResult<UndoReport> {
    run(
        cwd,
        env,
        opts,
        Default::default(),
        |_| Ok(()),
        consent,
        Default::default(),
    )
}
fn age(n: u64) -> String {
    match n {
        0..=4 => "just now".into(),
        5..=59 => format!("{n}s ago"),
        60..=3599 => format!("{}m ago", n / 60),
        3600..=86399 => format!("{}h ago", n / 3600),
        _ => format!("{}d ago", n / 86400),
    }
}

/// Execute with a deterministic subtree interruption.
/// ```
/// let _ = vibe_wt::run_undo_with_subtree_failpoint;
/// ```
pub fn run_undo_with_subtree_failpoint(
    cwd: &Path,
    env: &WtEnv,
    opts: UndoOptions,
    fp: SubtreeUndoFailpoint,
) -> WtResult<UndoReport> {
    run(
        cwd,
        env,
        &opts,
        Default::default(),
        |_| Ok(()),
        (false, false),
        fp,
    )
}

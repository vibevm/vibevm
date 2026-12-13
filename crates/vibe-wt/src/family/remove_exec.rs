//! Execute a preflighted family plan without holding the store lock over hooks or Git mutations.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
use super::{
    remove_plan::{Item, Pin, Plan},
    *,
};
use crate::{
    ApprovedHookPlan, RepoContext, ResolvedConfig, WorktreeInfo, WtEnv, WtResult,
    ops_remove::{RemovalControls, RemoveOptions, RemoveReport, remove_impl},
};
use crate::{git::canonicalize_with_parents, ops_remove::unmerged::*};
use std::path::{Path, PathBuf};

pub(crate) struct Guard<'a> {
    store: &'a FamilyStore,
    removing_paths: &'a [PathBuf],
    configured_paths: &'a [String],
    revision: u64,
    item: &'a Item,
    pub(crate) pin: Option<&'a Pin>,
}
impl Guard<'_> {
    pub(crate) fn check(&self, repo: &RepoContext, label: &str) -> WtResult<()> {
        if self.store.read()?.revision != self.revision {
            return Err(invalid("family revision changed during removal"));
        }
        self.item.verify(repo, self.pin)?;
        crate::borrow_guard::ensure_no_incoming_symlink_borrowers(
            repo,
            label,
            self.removing_paths,
            self.configured_paths,
        )
    }
    pub(crate) fn delete_integrated_ref(&self, repo: &RepoContext, branch: &str) -> WtResult<bool> {
        let oid = self
            .item
            .oid
            .as_ref()
            .ok_or_else(|| invalid("missing pinned source OID"))?;
        crate::ops_remove::branch_delete::delete_proven(repo, branch, oid)
    }
}
#[allow(clippy::too_many_arguments)]
pub(crate) fn run(
    repo: &RepoContext,
    cwd: &Path,
    env: &WtEnv,
    cfg: &ResolvedConfig,
    target: &WorktreeInfo,
    opts: &RemoveOptions,
    approved: &ApprovedHookPlan,
    controls: Option<RemovalControls>,
    on_removed: Option<&crate::ops_remove::OnRemoved>,
) -> WtResult<RemoveReport> {
    run_with_options(
        repo,
        cwd,
        env,
        cfg,
        target,
        opts,
        approved,
        controls,
        RemovalPolicy {
            purge_now: false,
            confirm_kill: false,
        },
        None,
        on_removed,
    )
}
pub(crate) struct RemovalPolicy {
    pub(crate) purge_now: bool,
    pub(crate) confirm_kill: bool,
}
// Merge supplies only its purge preference, never permission to signal holders.
impl From<bool> for RemovalPolicy {
    fn from(purge_now: bool) -> Self {
        Self {
            purge_now,
            confirm_kill: false,
        }
    }
}
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_with_options(
    repo: &RepoContext,
    cwd: &Path,
    env: &WtEnv,
    cfg: &ResolvedConfig,
    target: &WorktreeInfo,
    opts: &RemoveOptions,
    approved: &ApprovedHookPlan,
    controls: Option<RemovalControls>,
    policy: impl Into<RemovalPolicy>,
    already_leased_path: Option<&Path>,
    on_removed: Option<&crate::ops_remove::OnRemoved>,
) -> WtResult<RemoveReport> {
    let RemovalPolicy {
        purge_now,
        confirm_kill,
    } = policy.into();
    let store = FamilyStore::new(&repo.git_common_dir);
    let doc = reconcile(&store)?;
    let plan = Plan::build(
        repo,
        &doc,
        target,
        opts,
        controls,
        repo.default_branch_with_offline(env.offline)?.branch,
    )?;
    let paths: Vec<_> = plan
        .items
        .iter()
        .map(|it| canonicalize_with_parents(&it.wt.path))
        .collect();
    let held = already_leased_path.map(canonicalize_with_parents);
    if held.is_some() && (paths.len() != 1 || Some(paths[0].as_path()) != held.as_deref()) {
        return Err(invalid(
            "merge cleanup expected single already-leased source worktree",
        ));
    }
    let mut leases = Vec::new();
    for path in paths.iter().collect::<std::collections::BTreeSet<_>>() {
        if held.as_deref() != Some(path.as_path()) {
            leases.push(crate::lease::acquire_mutation_lease_guard(&repo.git_common_dir,path,"wait for the active agent to exit, or keep working in a sibling via `vibe agent <agent> +child`")?);
        }
    }
    let configured = collect_configured_hydrate_paths(cfg);
    crate::borrow_guard::ensure_no_incoming_symlink_borrowers(
        repo,
        target.branch.as_deref().unwrap_or("detached"),
        &paths,
        &configured,
    )?;
    preflight(repo, &doc, &plan, opts)?;
    let mut cancelled = Vec::new();
    let mut preserved = Vec::new();
    let mut revision = plan.revision;
    let mut removed = vec![];
    let mut last = None;
    for (i, item) in plan.items.iter().enumerate() {
        let id = &item.node.id;
        let mut physically_removed = false;
        let mut attempt = || -> WtResult<_> {
            if reconcile(&store)?.revision != revision {
                return Err(invalid("family revision drift"));
            }
            item.verify(repo, plan.pin.as_ref())?;
            let op = journal::reserve_remove_at(&store, id, opts.reparent, Some(revision))?;
            let guard = Guard {
                store: &store,
                removing_paths: &paths,
                configured_paths: &configured,
                revision: revision + 1,
                item,
                pin: plan.pin.as_ref(),
            };
            let result = remove_impl(
                repo,
                cwd,
                env,
                cfg,
                &item.wt,
                opts,
                approved,
                controls,
                &plan.default,
                &resolve_remove_integration_target(
                    repo,
                    &doc,
                    &item.wt.path,
                    plan.pin.as_ref().map(|p| p.branch.as_str()),
                    &plan.default,
                ),
                purge_now,
                confirm_kill,
                &guard,
                on_removed,
            );
            if result.is_err() {
                let inv = inventory::read(&repo.git_common_dir)?;
                physically_removed = !inv.contains_key(&item.node.git_id);
                if physically_removed {
                    commit_remove(&store, &op.op_id)?
                } else if Path::new(&item.node.path).is_dir() {
                    cancel_pending(&store, &op.op_id)?
                } else {
                    mark_partial(&store, &op.op_id)?
                }
                return result;
            }
            physically_removed = true;
            commit_remove(&store, &op.op_id)?;
            result
        };
        match attempt() {
            Ok(mut report) => {
                let label = |s: String| {
                    if paths.len() > 1 {
                        format!(
                            "{}:{s}",
                            paths[i].file_name().unwrap_or_default().to_string_lossy()
                        )
                    } else {
                        s
                    }
                };
                cancelled.extend(report.cancelled_hook_runs.drain(..).map(label));
                preserved.extend(report.preserved_outside_git.drain(..).map(label));
                removed.push(id.as_str());
                last = Some(report);
                revision += 2
            }
            Err(err) if opts.recursive => {
                if physically_removed {
                    removed.push(id)
                }
                let retained = if physically_removed { vec![] } else { vec![id] };
                let unattempted: Vec<_> = plan.items[i + 1..].iter().map(|n| &n.node.id).collect();
                return Err(invalid(format!(
                    "recursive removal stopped: {err}; removed={removed:?} retained={retained:?} unattempted={unattempted:?}"
                )));
            }
            Err(e) => return Err(e),
        }
    }
    let mut report = last.ok_or_else(|| invalid("empty removal plan"))?;
    report.cancelled_hook_runs = cancelled;
    report.preserved_outside_git = preserved;
    Ok(report)
}

pub(crate) fn preflight(
    repo: &RepoContext,
    doc: &FamilyDocument,
    plan: &Plan,
    opts: &RemoveOptions,
) -> WtResult<()> {
    let all = repo.list_worktrees()?;
    let bare = read_bare_head_branch_ref(repo)?;
    for item in &plan.items {
        if let Some(b) = item.wt.branch.as_deref().filter(|_| !opts.keep_branch) {
            crate::git::validate_branch_name(b)?;
            let path = canonicalize_with_parents(&item.wt.path);
            let target = resolve_remove_integration_target(
                repo,
                doc,
                &path,
                plan.pin.as_ref().map(|p| p.branch.as_str()),
                &plan.default,
            );
            if plan.pin.is_some()
                || opts.force_delete
                || (b != plan.default
                    && crate::git::integration::check_branch_integration(repo, b, &target)?
                        .is_integrated())
            {
                let refuse = |reason: &str| crate::WtError::SafetyGate {
                    gate: "branch-delete".into(),
                    path: path.clone(),
                    reason: format!("cannot delete branch `{b}`: {reason}"),
                };
                if all.iter().any(|w| {
                    canonicalize_with_parents(&w.path) != path && w.branch.as_deref() == Some(b)
                }) {
                    return Err(refuse(
                        "checked out in another worktree; pass `--keep-branch` to remove only this folder",
                    ));
                }
                if bare.as_deref() == Some(&format!("refs/heads/{b}")) {
                    return Err(refuse(
                        "bare repository HEAD points to it; pass `--keep-branch` or repoint bare HEAD first",
                    ));
                }
            }
        }
    }
    Ok(())
}

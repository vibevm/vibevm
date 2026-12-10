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
use std::path::Path;

pub(crate) struct Guard<'a> {
    store: &'a FamilyStore,
    revision: u64,
    item: &'a Item,
    pub(crate) pin: Option<&'a Pin>,
}
impl Guard<'_> {
    pub(crate) fn check(&self, repo: &RepoContext) -> WtResult<()> {
        if self.store.read()?.revision != self.revision {
            return Err(invalid("family revision changed during removal"));
        }
        self.item.verify(repo, self.pin)
    }
    pub(crate) fn delete_integrated_ref(&self, repo: &RepoContext, branch: &str) -> WtResult<bool> {
        let oid = self
            .item
            .oid
            .as_ref()
            .ok_or_else(|| invalid("missing pinned source OID"))?;
        repo.git_checked(
            &repo.git_common_dir,
            &["update-ref", "-d", &format!("refs/heads/{branch}"), oid],
        )?;
        Ok(true)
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
            Ok(report) => {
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
    last.ok_or_else(|| invalid("empty removal plan"))
}

//! Immutable removal snapshots and preflight checks shared by every caller.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
use super::*;
use crate::{
    RemoveOptions, RepoContext, WorktreeInfo, WtResult, branch_oid, lock_guard,
    ops_remove::{RemovalControls, check_all_six_gates},
};
use std::{path::Path, time::Duration};

pub(crate) struct Item {
    pub(crate) node: FamilyNode,
    pub(crate) wt: WorktreeInfo,
    pub(crate) oid: Option<String>,
}
pub(crate) struct Pin {
    pub(crate) branch: String,
    pub(crate) oid: String,
    parent: Option<FamilyNode>,
}
pub(crate) struct Plan {
    pub(crate) items: Vec<Item>,
    pub(crate) pin: Option<Pin>,
    pub(crate) default: String,
    pub(crate) revision: u64,
}
impl Pin {
    fn verify(&self, repo: &RepoContext, inv: &inventory::Inventory) -> WtResult<()> {
        if let Some(n) = &self.parent
            && !inv.get(&n.git_id).is_some_and(|w| {
                w.path == n.path && w.branch == n.branch && w.oid.as_ref() == Some(&self.oid)
            })
        {
            return Err(invalid("surviving parent checkout changed"));
        }
        if branch_oid(repo, &self.branch)? != self.oid {
            return Err(invalid("surviving integration target changed"));
        }
        Ok(())
    }
}
impl Item {
    pub(crate) fn verify(&self, repo: &RepoContext, pin: Option<&Pin>) -> WtResult<()> {
        let inv = inventory::read(&repo.git_common_dir)?;
        if !inv.get(&self.node.git_id).is_some_and(|w| {
            w.path == self.node.path && w.branch == self.node.branch && w.oid == self.oid
        }) {
            return Err(invalid(format!(
                "checkout identity changed for {}",
                self.node.id
            )));
        }
        if let Some(pin) = pin {
            pin.verify(repo, &inv)?;
            let oid = self.oid.as_ref().ok_or_else(|| invalid("unborn source"))?;
            let out = repo.git(
                &repo.git_common_dir,
                &["merge-base", "--is-ancestor", oid, &pin.oid],
            )?;
            if !out.success {
                return Err(invalid(format!(
                    "source not integrated into pinned {} at {}",
                    pin.branch, pin.oid
                )));
            }
        }
        Ok(())
    }
}
impl Plan {
    pub(crate) fn build(
        repo: &RepoContext,
        doc: &FamilyDocument,
        wt: &WorktreeInfo,
        opts: &RemoveOptions,
        controls: Option<RemovalControls>,
        default: String,
    ) -> WtResult<Self> {
        if opts.recursive
            && (opts.reparent
                || opts.force
                || opts.force_delete
                || controls.is_some_and(|c| c.reap || c.kill_holders))
        {
            return Err(invalid(
                "--recursive conflicts with --reparent, --force, --force-delete, --kill-holders and --reap",
            ));
        }
        let root = merge_target::at_path(doc, &wt.path)?;
        let descendants = render::children(doc, Some(&root.id));
        if root.git_id == "primary" {
            return Err(crate::WtError::SafetyGate {
                gate: "main-worktree".into(),
                path: wt.path.clone(),
                reason: "cannot remove the primary/main repository worktree".into(),
            });
        }
        if !opts.recursive && !opts.reparent && !descendants.is_empty() {
            return Err(invalid(format!(
                "living children {:?}; use --reparent or --recursive",
                descendants.iter().map(|n| &n.id).collect::<Vec<_>>()
            )));
        }
        let mut order = vec![];
        let mut stack = vec![(root, false)];
        while let Some((n, visited)) = stack.pop() {
            if visited || !opts.recursive {
                order.push(n)
            } else {
                stack.push((n, true));
                stack.extend(
                    render::children(doc, Some(&n.id))
                        .into_iter()
                        .rev()
                        .map(|c| (c, false)),
                )
            }
        }
        let pin = if opts.recursive {
            let parent = render::lineage(doc, root)
                .into_iter()
                .rev()
                .skip(1)
                .find(|p| p.branch.is_some())
                .cloned();
            let branch = parent
                .as_ref()
                .and_then(|p| p.branch.clone())
                .unwrap_or_else(|| default.clone());
            if order.iter().any(|n| n.branch.as_ref() == Some(&branch)) {
                return Err(invalid("no integration target outside deletion set"));
            }
            Some(Pin {
                oid: branch_oid(repo, &branch)?,
                branch,
                parent,
            })
        } else {
            None
        };
        let inv = inventory::read(&repo.git_common_dir)?;
        let wts = repo.list_worktrees()?;
        let mut blockers = vec![];
        let mut items = vec![];
        for n in order {
            let check = || {
                let wt = wts
                    .iter()
                    .find(|w| w.path == Path::new(&n.path) && w.branch == n.branch)
                    .ok_or_else(|| invalid("checkout disappeared or changed"))?
                    .clone();
                let item = Item {
                    oid: inv.get(&n.git_id).and_then(|w| w.oid.clone()),
                    node: n.clone(),
                    wt,
                };
                if doc
                    .pending
                    .values()
                    .any(|p| p.node_id == n.id || p.parent_id.as_ref() == Some(&n.id))
                {
                    return Err(invalid("pending family operation"));
                }
                let (admin, _) = check_all_six_gates(
                    repo,
                    &item.wt.path,
                    n.branch.as_deref(),
                    &default,
                    opts,
                    false,
                )?;
                if opts.recursive {
                    item.verify(repo, pin.as_ref())?;
                    lock_guard::require(
                        &[(&item.wt.path, &admin.wt_admin_dir)],
                        controls.map_or(Duration::ZERO, |c| c.wait),
                        repo.lock_scope,
                    )?
                }
                Ok(item)
            };
            match check() {
                Ok(i) => items.push(i),
                Err(e) if opts.recursive => blockers.push(format!("{}: {e}", n.id)),
                Err(e) => return Err(e),
            }
        }
        if !blockers.is_empty() {
            return Err(invalid(format!(
                "recursive preflight blocked: {}",
                blockers.join("; ")
            )));
        }
        Ok(Self {
            items,
            pin,
            default,
            revision: doc.revision,
        })
    }
}

//! Short transactions bracket (but never encompass) checkout, hooks, and transfer.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
use super::{
    inventory::{self, Checkout},
    *,
};
use crate::WtResult;
use std::path::Path;

fn removing(d: &FamilyDocument, id: &str) -> bool {
    d.pending
        .values()
        .any(|p| p.kind != PendingKind::Create && p.node_id == id)
}
fn available<'a>(d: &'a FamilyDocument, id: &str) -> WtResult<&'a FamilyNode> {
    d.nodes
        .get(id)
        .filter(|_| !removing(d, id))
        .ok_or_else(|| invalid(format!("missing or removal-reserved node {id}")))
}
fn operation<'a>(d: &'a FamilyDocument, id: &str) -> WtResult<&'a PendingOp> {
    d.pending
        .get(id)
        .ok_or_else(|| invalid(format!("unknown reservation {id}")))
}

/// Reserve a never-reused child ID before invoking Git.
/// ```no_run
/// # use vibe_wt::family::*; use std::path::Path;
/// # let s = FamilyStore::new(Path::new("/repo/.git"));
/// let op = reserve_create(&s, "wt0", "feature", Path::new("/feature"), "base-oid")?;
/// # Ok::<(), vibe_wt::WtError>(())
/// ```
pub fn reserve_create(
    s: &FamilyStore,
    parent: &str,
    branch: &str,
    path: &Path,
    oid: &str,
) -> WtResult<PendingOp> {
    crate::validate_branch_name(branch)?;
    inventory::path_text(path)?;
    if !path.is_absolute() || oid.is_empty() {
        return Err(invalid("create requires absolute path and pinned base OID"));
    }
    let path = inventory::path_text(&crate::canonicalize_with_parents(path))?;
    s.change(|d| {
        let parent_node = available(d, parent)?;
        let inv = inventory::read(&s.common)?;
        if !inv.contains_key(&parent_node.git_id) {
            return Err(invalid("create parent disappeared; reconcile first"));
        }
        if inv
            .values()
            .any(|w| w.path == path || w.branch.as_deref() == Some(branch))
        {
            return Err(invalid("worktree path or branch already checked out"));
        }
        if d.nodes
            .values()
            .any(|n| n.path == path || n.branch.as_deref() == Some(branch))
        {
            return Err(invalid("worktree path or branch already in use"));
        }
        let (node_id, _) = d.allocate()?;
        let op = PendingOp {
            op_id: format!("create-{node_id}"),
            node_id,
            kind: PendingKind::Create,
            parent_id: Some(parent.into()),
            expected_path: path.clone(),
            expected_branch: Some(branch.into()),
            expected_oid: Some(oid.into()),
            phase: PendingPhase::Reserved,
            created_at_ms: now_ms(),
        };
        d.pending.insert(op.op_id.clone(), op.clone());
        Ok(op)
    })
    .map(|(op, _)| op)
}

/// Record progress under the reservation, without changing any live edge.
/// ```no_run
/// # use vibe_wt::family::*; fn run(s:&FamilyStore)->vibe_wt::WtResult<()> {
/// mark_phase(s,"create-wt1",PendingPhase::Transferring)
/// # }
/// ```
pub fn mark_phase(s: &FamilyStore, id: &str, phase: PendingPhase) -> WtResult<()> {
    s.change(|d| {
        let p = d
            .pending
            .get_mut(id)
            .ok_or_else(|| invalid("missing reservation"))?;
        p.phase = phase;
        Ok(())
    })
    .map(|_| ())
}

/// Retain failed work for inspection. No checkout is imported by this operation.
/// ```no_run
/// # use vibe_wt::family::*; fn run(s:&FamilyStore)->vibe_wt::WtResult<()> {
/// mark_partial(s,"create-wt1")
/// # }
/// ```
pub fn mark_partial(s: &FamilyStore, id: &str) -> WtResult<()> {
    mark_phase(s, id, PendingPhase::Partial)
}

/// Publish after the caller has verified transfer and init. Rechecks the checkout's path, branch and HEAD.
/// ```no_run
/// # use vibe_wt::family::*; fn run(s:&FamilyStore)->vibe_wt::WtResult<FamilyNode> {
/// commit_create(s,"create-wt1",TransferMode::DirtyCopy)
/// # }
/// ```
pub fn commit_create(s: &FamilyStore, id: &str, mode: TransferMode) -> WtResult<FamilyNode> {
    if !matches!(mode, TransferMode::DirtyCopy | TransferMode::CommitsOnly) {
        return Err(invalid("invalid child transfer mode"));
    }
    s.change(|d| {
        let p = operation(d, id)?.clone();
        if p.kind != PendingKind::Create {
            return Err(invalid("not a create intent"));
        }
        let parent = available(
            d,
            p.parent_id
                .as_deref()
                .ok_or_else(|| invalid("missing create parent"))?,
        )?;
        let inv = inventory::read(&s.common)?;
        if !inv.contains_key(&parent.git_id) {
            return Err(invalid("create parent disappeared"));
        }
        let (git_id, _) = inv
            .iter()
            .find(|(_, w)| {
                w.path == p.expected_path
                    && w.branch == p.expected_branch
                    && w.oid == p.expected_oid
            })
            .ok_or_else(|| invalid("child checkout no longer matches pinned create intent"))?;
        let node = FamilyNode {
            rainbow_slot: super::validate::number(&p.node_id)?,
            id: p.node_id,
            parent_id: p.parent_id,
            git_id: git_id.clone(),
            path: p.expected_path,
            branch: p.expected_branch,
            created_from_oid: p.expected_oid,
            transfer_mode: mode,
            reparented_from: None,
            created_at_ms: p.created_at_ms,
        };
        d.pending.remove(id);
        d.nodes.insert(node.id.clone(), node.clone());
        super::reconcile::sync_node_edits(d);
        if let Some(place) = d.places.get_mut(&node.id) {
            place.head_cursor = Some(HeadCursor {
                head_oid: node.created_from_oid.clone(),
                attached_branch: node.branch.clone(),
                reflog_tip_entry: None,
            });
        }
        if let Some(name) = &node.branch {
            let key = local_branch_ref(name);
            let parent = node
                .parent_id
                .as_ref()
                .and_then(|id| d.places.get(id))
                .and_then(|p| p.attachment.attached_branch())
                .map(local_branch_ref)
                .filter(|k| d.branches.contains_key(k));
            let branch = d
                .branches
                .get_mut(&key)
                .ok_or_else(|| invalid("missing created branch"))?;
            branch.logical_parent = parent.clone();
            branch.merge_target = parent;
            branch.last_tip = node.created_from_oid.clone();
            branch.fork_frontier = node
                .created_from_oid
                .clone()
                .filter(|o| is_valid_hex_oid(o))
                .into_iter()
                .collect();
            branch.fork_confidence = ForkConfidence::Recorded;
        }
        Ok(node)
    })
    .map(|(n, _)| n)
}

/// Reserve exclusive removal. Non-leaves require explicit promotion; a pending new child always blocks.
/// ```no_run
/// # use vibe_wt::family::*; fn run(s:&FamilyStore)->vibe_wt::WtResult<PendingOp> {
/// reserve_remove(s,"wt1",false)
/// # }
/// ```
pub fn reserve_remove(s: &FamilyStore, node: &str, reparent: bool) -> WtResult<PendingOp> {
    reserve_remove_at(s, node, reparent, None)
}
pub(super) fn reserve_remove_at(
    s: &FamilyStore,
    node: &str,
    reparent: bool,
    revision: Option<u64>,
) -> WtResult<PendingOp> {
    s.change(|d| {
        if revision.is_some_and(|r| r != d.revision) {
            return Err(invalid("family revision drift"));
        }
        let n = available(d, node)?;
        if node == "wt0"
            || d.pending
                .values()
                .any(|p| p.parent_id.as_deref() == Some(node))
        {
            return Err(invalid(
                "primary or parent of pending operation cannot be removed",
            ));
        }
        let children = render::children(d, Some(node));
        if !reparent && !children.is_empty() {
            let default = d
                .nodes
                .values()
                .find(|r| r.git_id == "primary")
                .and_then(|r| r.branch.as_deref())
                .unwrap_or("primary");
            return Err(living_children_error(d, n, &children, default));
        }
        let inv = inventory::read(&s.common)?;
        let observed = inv
            .get(&n.git_id)
            .filter(|w| w.path == n.path && w.branch == n.branch)
            .ok_or_else(|| invalid("remove target disappeared or changed; reconcile first"))?;
        let op = PendingOp {
            op_id: format!("remove-{node}-{}", d.revision),
            kind: if reparent {
                PendingKind::ReparentRemove
            } else {
                PendingKind::Remove
            },
            node_id: node.into(),
            parent_id: n.parent_id.clone(),
            expected_path: n.path.clone(),
            expected_branch: n.branch.clone(),
            expected_oid: observed.oid.clone(),
            phase: PendingPhase::Reserved,
            created_at_ms: now_ms(),
        };
        d.pending.insert(op.op_id.clone(), op.clone());
        Ok(op)
    })
    .map(|(p, _)| p)
}

/// Complete a removal after Git confirms absence; surviving children move up one edge.
/// ```no_run
/// # use vibe_wt::family::*; fn run(s:&FamilyStore,id:&str)->vibe_wt::WtResult<()> {
/// commit_remove(s,id)
/// # }
/// ```
pub fn commit_remove(s: &FamilyStore, id: &str) -> WtResult<()> {
    s.change(|d| {
        let p = operation(d, id)?.clone();
        if p.kind == PendingKind::Create {
            return Err(invalid("not a remove intent"));
        }
        let node = &d.nodes[&p.node_id];
        if inventory::read(&s.common)?.contains_key(&node.git_id) {
            return Err(invalid("reserved checkout still present"));
        }
        let parent = node.parent_id.clone();
        for n in d
            .nodes
            .values_mut()
            .filter(|n| n.parent_id.as_ref() == Some(&p.node_id))
        {
            n.reparented_from = n.parent_id.take();
            n.parent_id.clone_from(&parent)
        }
        d.nodes.remove(&p.node_id);
        d.pending.remove(id);
        super::reconcile::sync_node_edits(d);
        super::reconcile_branches::refresh(d, &s.common)?;
        d.sync_legacy_nodes();
        Ok(())
    })
    .map(|_| ())
}

pub(super) fn matches_create(p: &PendingOp, w: &Checkout) -> bool {
    p.kind == PendingKind::Create && (p.expected_path == w.path || p.expected_branch == w.branch)
}

/// Release an abandoned reservation; a partial checkout must first be cleaned up or explicitly committed.
/// ```no_run
/// # use vibe_wt::family::*; fn run(s:&FamilyStore,id:&str)->vibe_wt::WtResult<()> {
/// cancel_pending(s,id)
/// # }
/// ```
pub fn cancel_pending(s: &FamilyStore, id: &str) -> WtResult<()> {
    s.change(|d| {
        let p = operation(d, id)?;
        if p.kind == PendingKind::Create
            && inventory::read(&s.common)?
                .values()
                .any(|w| matches_create(p, w))
        {
            return Err(invalid("partial checkout still present"));
        }
        d.pending.remove(id);
        Ok(())
    })
    .map(|_| ())
}

/// Change only the family edge, after checking live endpoints, reservations, and the graph for cycles.
/// ```no_run
/// # use vibe_wt::family::*; fn run(s:&FamilyStore)->vibe_wt::WtResult<()> {
/// reparent_node(s,"wt2","wt1")
/// # }
/// ```
pub fn reparent_node(s: &FamilyStore, node: &str, onto: &str) -> WtResult<()> {
    s.change(|d| {
        if node == "wt0" || node == onto {
            return Err(invalid("cannot reparent primary or self"));
        }
        let inv = inventory::read(&s.common)?;
        for id in [node, onto] {
            if !inv.contains_key(&available(d, id)?.git_id) {
                return Err(invalid("reparent endpoint no longer live"));
            }
        }
        let n = d
            .nodes
            .get_mut(node)
            .ok_or_else(|| invalid("missing target"))?;
        if n.parent_id.as_deref() != Some(onto) {
            n.reparented_from = n.parent_id.replace(onto.into())
        }
        super::reconcile::sync_node_edits(d);
        Ok(())
    })
    .map(|_| ())
}

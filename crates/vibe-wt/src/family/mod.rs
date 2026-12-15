//! Versioned, repository-local worktree family and intent journal.
//!
//! ```no_run
//! use vibe_wt::family::{FamilyStore, reconcile};
//! let store = FamilyStore::new(std::path::Path::new("/repo/.git"));
//! let family = reconcile(&store)?;
//! # Ok::<(), vibe_wt::WtError>(())
//! ```
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
mod backend;
mod branch_ops;
pub use branch_ops::*;
mod init;
mod invariants;
mod inventory;
mod journal;
mod lock;
pub(crate) mod merge_target;
mod migration;
mod model;
mod places_branches;
mod reconcile;
mod relabel;
pub use relabel::{PlaceRelabelReport, run_place_relabel};
mod reconcile_branches;
pub(crate) mod remove_exec;
pub(crate) mod remove_plan;
pub(crate) mod render;
pub(crate) mod reparent_hydrate;
mod seven_invariants;
mod seven_invariants_check;
mod shadow;
mod store;
pub use seven_invariants::*;
pub use seven_invariants_check::verify_seven_invariants;
#[cfg(test)]
mod tests;
pub(crate) mod transfer;
mod transfer_files;
mod validate;

pub use init::{InitReport, ensure_initialized, is_readonly_fs_error};
pub use invariants::{InvariantReport, verify_family_invariants};
pub use journal::{
    cancel_pending, commit_create, commit_remove, mark_partial, mark_phase, reparent_node,
    reserve_create, reserve_remove,
};
pub use jsonslug::ProjectionStatus;
pub use migration::reject_v1_writer_on_snapshot;
pub use model::{
    FamilyDocument, FamilyNode, FamilySelector, PendingKind, PendingOp, PendingPhase, TransferMode,
};
pub use places_branches::*;
pub use reconcile::set_place_label;
pub use reconcile::{
    overlay_live_inventory, reconcile, register_added_worktree, register_added_worktree_with_parent,
};
pub use reconcile_branches::{record_cached_pr_observation, set_branch_shelf_id};
pub use shadow::ShadowFlushReport;
pub use store::FamilyStore;

fn node_label(n: &FamilyNode) -> &str {
    n.branch.as_deref().unwrap_or(&n.path)
}

fn living_children_error(
    doc: &FamilyDocument,
    target: &FamilyNode,
    children: &[&FamilyNode],
    default: &str,
) -> crate::WtError {
    let reparent_to = render::lineage(doc, target)
        .into_iter()
        .rev()
        .skip(1)
        .next()
        .map(node_label)
        .unwrap_or(default)
        .to_owned();
    let list = children
        .iter()
        .map(|c| format!("`{}`", node_label(c)))
        .collect::<Vec<_>>()
        .join(", ");
    crate::WtError::LivingChildren {
        target: node_label(target).to_owned(),
        children: list,
        reparent_to,
    }
}

fn invalid(message: impl Into<String>) -> crate::WtError {
    crate::WtError::InvalidInput {
        field: "worktree family".into(),
        reason: message.into(),
    }
}

fn now_ms() -> u64 {
    chrono::Utc::now()
        .timestamp_millis()
        .try_into()
        .unwrap_or_default()
}

pub(crate) fn plan_removed_family_node(
    doc: &mut FamilyDocument,
    n: &crate::ops_journal::RemovedNodeRecord,
    git: Option<String>,
) -> crate::WtResult<()> {
    let Some(id) = &n.node_id else { return Ok(()) };
    let path = n
        .worktree_path
        .to_str()
        .ok_or_else(|| invalid("non-UTF8 path"))?
        .to_owned();
    if let Some(existing) = doc.nodes.get(id) {
        if git.as_ref() == Some(&existing.git_id)
            && existing.path == path
            && existing.branch == n.branch
            && existing.parent_id == n.parent_id
        {
            return Ok(());
        }
        return Err(invalid("family ID occupied"));
    }
    if doc
        .pending
        .values()
        .any(|op| op.node_id == *id || op.expected_path == path)
    {
        return Err(invalid("family operation pending"));
    }
    for (child, parent) in &n.reparented_children {
        let c = doc
            .nodes
            .get_mut(child)
            .ok_or_else(|| invalid("missing reparented child"))?;
        if c.parent_id != *parent {
            return Err(invalid("child parent changed"));
        }
        c.parent_id = Some(id.clone());
        c.reparented_from = None;
    }
    let rainbow_slot = (1..)
        .find(|s| !doc.nodes.values().any(|n| n.rainbow_slot == *s))
        .ok_or_else(|| invalid("no family slots"))?;
    doc.nodes.insert(
        id.clone(),
        FamilyNode {
            id: id.clone(),
            parent_id: n.parent_id.clone(),
            git_id: git.unwrap_or_else(|| format!("worktrees/preview-{id}")),
            path,
            branch: n.branch.clone(),
            created_from_oid: n.created_from_oid.clone(),
            transfer_mode: n.transfer_mode.unwrap_or(TransferMode::Discovered),
            rainbow_slot,
            reparented_from: None,
            created_at_ms: now_ms(),
        },
    );
    reconcile::sync_node_edits(doc);
    doc.validate()
}
pub(crate) fn restore_removed_family_node(
    repo: &crate::RepoContext,
    n: &crate::ops_journal::RemovedNodeRecord,
) -> crate::WtResult<()> {
    let admin = crate::ops_remove::gates::verify_ownership_backlink(repo, &n.worktree_path)?;
    FamilyStore::new(&repo.git_common_dir).change(|d| {
        plan_removed_family_node(d, n, Some(format!("worktrees/{}", admin.reg_id)))?;
        if let Some(id) = &n.node_id
            && let Some(place) = d.places.get_mut(id)
        {
            place.head_cursor = Some(HeadCursor {
                head_oid: n.head_oid.clone(),
                attached_branch: n.branch.clone(),
                reflog_tip_entry: None,
            });
        }
        reconcile_branches::refresh(d, &repo.git_common_dir)?;
        d.sync_legacy_nodes();
        Ok(())
    })?;
    Ok(())
}

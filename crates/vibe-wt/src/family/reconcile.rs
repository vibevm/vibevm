//! Overlay Git observations separately from recovery of durable intents.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
use super::{
    inventory::{Checkout, Inventory},
    journal::matches_create,
    *,
};
use crate::WtResult;
use std::{collections::BTreeSet, path::Path};

fn discover(d: &mut FamilyDocument, git_id: String, w: Checkout) -> WtResult<()> {
    if d.pending.values().any(|op| matches_create(op, &w)) {
        return Ok(());
    }
    let (id, slot, mode, parent) = if git_id == "primary" {
        ("wt0".to_owned(), 0, TransferMode::Root, None)
    } else {
        let (id, slot) = d.allocate()?;
        (
            id,
            slot,
            TransferMode::Discovered,
            d.nodes.get("wt0").map(|n| n.id.clone()),
        )
    };
    d.nodes.insert(
        id.clone(),
        FamilyNode {
            id,
            parent_id: parent,
            git_id,
            path: w.path,
            branch: w.branch,
            created_from_oid: w.oid,
            transfer_mode: mode,
            rainbow_slot: slot,
            reparented_from: None,
            created_at_ms: now_ms(),
        },
    );
    Ok(())
}

pub(super) fn overlay(d: &mut FamilyDocument, mut inv: Inventory) -> WtResult<()> {
    let old = d.nodes.clone();
    d.nodes.retain(|_, n| {
        if let Some(w) = inv.remove(&n.git_id) {
            n.path = w.path;
            n.branch = w.branch;
            true
        } else {
            false
        }
    });
    let living: BTreeSet<_> = d.nodes.keys().cloned().collect();
    for n in d.nodes.values_mut() {
        let mut parent = n.parent_id.as_ref();
        while let Some(id) = parent {
            if living.contains(id) {
                break;
            }
            parent = old[id].parent_id.as_ref();
        }
        if parent != n.parent_id.as_ref() {
            let nearest = parent.cloned();
            n.reparented_from = n.parent_id.take();
            n.parent_id = nearest;
        }
    }
    // Admin IDs are lexically ordered, not necessarily primary-first.
    if let Some(w) = inv.remove("primary") {
        discover(d, "primary".into(), w)?;
    }
    for (git_id, w) in inv {
        discover(d, git_id, w)?;
    }
    Ok(())
}

/// Observe a live family without locking, publishing, or recovering pending operations.
pub fn overlay_live_inventory(s: &FamilyStore) -> WtResult<FamilyDocument> {
    let mut doc = s.read()?;
    overlay(&mut doc, inventory::read(&s.common)?)?;
    Ok(doc)
}

/// Register just the newly added checkout; concurrent operations retain their phases.
pub fn register_added_worktree(s: &FamilyStore, added_path: &Path) -> WtResult<FamilyDocument> {
    let path = crate::canonicalize_with_parents(added_path);
    s.change(|d| {
        let (id, w) = inventory::read(&s.common)?
            .into_iter()
            .find(|(_, w)| Path::new(&w.path) == path)
            .ok_or_else(|| invalid("added worktree not found in Git inventory"))?;
        if !d.nodes.values().any(|n| n.git_id == id) {
            discover(d, id, w)?;
        }
        Ok(())
    })
    .map(|(_, d)| d)
}

/// Refresh a family and recover unfinished intents, returning the committed version.
/// ```no_run
/// use vibe_wt::family::{FamilyStore,reconcile};
/// let store=FamilyStore::new(std::path::Path::new("/repo/.git"));
/// let family=reconcile(&store)?;
/// assert_eq!(family.schema,1);
/// # Ok::<(), vibe_wt::WtError>(())
/// ```
pub fn reconcile(s: &FamilyStore) -> WtResult<FamilyDocument> {
    s.change(|d| {
        overlay(d, inventory::read(&s.common)?)?;
        d.pending.retain(|_, p| {
            p.phase = PendingPhase::Partial;
            p.kind == PendingKind::Create || d.nodes.contains_key(&p.node_id)
        });
        Ok(())
    })
    .map(|(_, d)| d)
}

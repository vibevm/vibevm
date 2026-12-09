//! Reconcile a complete inventory, never treating a failed observation as an empty inventory.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
use super::{journal::matches_create, *};
use crate::WtResult;
use std::collections::BTreeSet;

/// Refresh a family from Git, returning the exact version committed (or observed unchanged).
/// An unfinished create remains reserved; a missing removal target finalizes its intent.
/// ```no_run
/// use vibe_wt::family::{FamilyStore,reconcile};
/// let store=FamilyStore::new(std::path::Path::new("/repo/.git"));
/// let family=reconcile(&store)?;
/// assert_eq!(family.schema,1);
/// # Ok::<(), vibe_wt::WtError>(())
/// ```
pub fn reconcile(s: &FamilyStore) -> WtResult<FamilyDocument> {
    s.change(|d| {
        let inv = inventory::read(&s.common)?;
        let old = d.nodes.clone();
        let mut known = BTreeSet::new();
        d.nodes.retain(|_, n| {
            if let Some(w) = inv.get(&n.git_id) {
                n.path.clone_from(&w.path);
                n.branch.clone_from(&w.branch);
                known.insert(n.git_id.clone());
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
                parent = old[id].parent_id.as_ref()
            }
            if parent != n.parent_id.as_ref() {
                let nearest = parent.cloned();
                n.reparented_from = n.parent_id.take();
                n.parent_id = nearest
            }
        }
        d.pending.retain(|_, p| {
            p.phase = PendingPhase::Partial;
            p.kind == PendingKind::Create || living.contains(&p.node_id)
        });
        for (git_id, w) in inv {
            if known.contains(&git_id) || d.pending.values().any(|op| matches_create(op, &w)) {
                continue;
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
        }
        Ok(())
    })
    .map(|(_, d)| d)
}

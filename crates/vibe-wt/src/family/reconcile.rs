//! Overlay Git observations separately from recovery of durable intents.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
use super::{
    inventory::{Checkout, Inventory},
    journal::matches_create,
    *,
};
use crate::WtResult;
use std::{collections::BTreeSet, path::Path};

pub(super) fn sync_node_edits(d: &mut FamilyDocument) {
    d.places.retain(|id, _| d.nodes.contains_key(id));
    for (id, n) in &d.nodes {
        let p = d.places.entry(id.clone()).or_insert_with(|| {
            PlaceRecord::from_node(
                n,
                n.branch
                    .as_ref()
                    .map_or(PlaceAttachment::Detached { oid: None }, |b| {
                        PlaceAttachment::Attached { branch: b.clone() }
                    }),
                None,
            )
        });
        p.path.clone_from(&n.path);
        p.parent_place.clone_from(&n.parent_id);
        p.reparented_from.clone_from(&n.reparented_from);
        if let Some(b) = p.attachment.attached_branch() {
            let key = local_branch_ref(b);
            d.branches
                .entry(key.clone())
                .or_insert_with(|| {
                    BranchRecord::observed(
                        key,
                        p.head_cursor.as_ref().and_then(|c| c.head_oid.clone()),
                        BranchHome::Active {
                            place_id: id.clone(),
                        },
                        p.created_at_ms,
                    )
                })
                .home = BranchHome::Active {
                place_id: id.clone(),
            };
        }
    }
    for b in d.branches.values_mut() {
        if matches!(&b.home, BranchHome::Active { place_id } | BranchHome::Deferred { place_id } if !d.places.contains_key(place_id))
        {
            b.home = BranchHome::Shelved;
        }
    }
    d.sync_legacy_nodes();
}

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
    let (attachment, cursor) = inventory::observed(&w);
    let n = FamilyNode {
        id: id.clone(),
        parent_id: parent,
        git_id,
        path: w.path,
        branch: w.branch,
        created_from_oid: w.oid,
        transfer_mode: mode,
        rainbow_slot: slot,
        reparented_from: None,
        created_at_ms: now_ms(),
    };
    d.places
        .insert(id, PlaceRecord::from_node(&n, attachment, cursor));
    d.sync_legacy_nodes();
    Ok(())
}

pub(super) fn overlay(d: &mut FamilyDocument, mut inv: Inventory, common: &Path) -> WtResult<()> {
    let old = d.places.clone();
    d.places.retain(|_, p| {
        if let Some(w) = inv.remove(&p.git_id) {
            let (attachment, mut cursor) = inventory::observed(&w);
            if let (Some(c), Some(previous)) = (&mut cursor, &p.head_cursor) {
                if c.head_oid == previous.head_oid && c.attached_branch == previous.attached_branch
                {
                    c.reflog_tip_entry.clone_from(&previous.reflog_tip_entry);
                }
            }
            p.path = w.path;
            p.attachment = attachment;
            p.head_cursor = cursor;
            true
        } else {
            false
        }
    });
    let living: BTreeSet<_> = d.places.keys().cloned().collect();
    for p in d.places.values_mut() {
        let mut parent = p.parent_place.as_ref();
        while let Some(id) = parent {
            if living.contains(id) {
                break;
            }
            parent = old.get(id).and_then(|n| n.parent_place.as_ref());
        }
        if parent != p.parent_place.as_ref() {
            let nearest = parent.cloned();
            p.reparented_from = p.parent_place.take();
            p.parent_place = nearest;
        }
    }
    d.sync_legacy_nodes();
    if let Some(w) = inv.remove("primary") {
        discover(d, "primary".into(), w)?;
    }
    for (git_id, w) in inv {
        discover(d, git_id, w)?;
    }
    for (id, p) in &mut d.places {
        let prior = old.get(id).and_then(|p| p.head_cursor.as_ref());
        if let Some(c) = &mut p.head_cursor
            && !matches!(p.attachment, PlaceAttachment::Missing)
            && Path::new(&p.path).is_dir()
            && c.head_oid.is_some()
            && prior.is_some_and(|prev| {
                prev.head_oid != c.head_oid || prev.attached_branch != c.attached_branch
            })
        {
            let out = super::reconcile_branches::git(
                Path::new(&p.path),
                &["log", "-g", "--format=%H%x09%gs", "-n", "1", "HEAD"],
                false,
            )?;
            c.reflog_tip_entry = (!out.trim().is_empty()).then(|| out.trim().to_owned());
        }
    }
    super::reconcile_branches::refresh(d, common)?;
    d.sync_legacy_nodes();
    Ok(())
}

/// Observe a live family without locking, publishing, or recovering pending operations.
pub fn overlay_live_inventory(s: &FamilyStore) -> WtResult<FamilyDocument> {
    let mut doc = s.read()?;
    overlay(&mut doc, inventory::read(&s.common)?, &s.common)?;
    Ok(doc)
}

/// Register just the newly added checkout; concurrent operations retain their phases.
pub fn register_added_worktree(s: &FamilyStore, added_path: &Path) -> WtResult<FamilyDocument> {
    register_added_worktree_with_parent(s, added_path, None)
}

/// Register a checkout and retain a known local creation parent.
pub fn register_added_worktree_with_parent(
    s: &FamilyStore,
    added_path: &Path,
    created_from_branch: Option<&str>,
) -> WtResult<FamilyDocument> {
    let path = crate::canonicalize_with_parents(added_path);
    s.change(|d| {
        let mut inv = inventory::read(&s.common)?;
        let id = inv
            .iter()
            .find(|(_, w)| Path::new(&w.path) == path)
            .map(|(id, _)| id.clone())
            .ok_or_else(|| invalid("added worktree not found in Git inventory"))?;
        for p in d.places.values_mut() {
            let Some(obs) = inv.get(&p.git_id) else {
                p.attachment = PlaceAttachment::Missing;
                continue;
            };
            let prior = p.head_cursor.clone();
            let (attachment, mut cursor) = inventory::observed(obs);
            if let Some(c) = &mut cursor {
                if let Some(prev) = prior.as_ref().filter(|prev| {
                    prev.head_oid == c.head_oid && prev.attached_branch == c.attached_branch
                }) {
                    c.reflog_tip_entry.clone_from(&prev.reflog_tip_entry);
                } else if !matches!(attachment, PlaceAttachment::Missing)
                    && Path::new(&obs.path).is_dir()
                    && c.head_oid.is_some()
                {
                    let out = super::reconcile_branches::git(
                        Path::new(&obs.path),
                        &["log", "-g", "--format=%H%x09%gs", "-n", "1", "HEAD"],
                        false,
                    )?;
                    c.reflog_tip_entry = (!out.trim().is_empty()).then(|| out.trim().to_owned());
                }
            }
            p.path.clone_from(&obs.path);
            p.attachment = attachment;
            p.head_cursor = cursor;
        }
        if !d.places.values().any(|p| p.git_id == id) {
            let w = inv
                .remove(&id)
                .ok_or_else(|| invalid("missing added checkout"))?;
            discover(d, id, w)?;
        }
        super::reconcile_branches::refresh(d, &s.common)?;
        if let Some(parent) = created_from_branch
            && let Some(new_branch) = d
                .places
                .values()
                .find(|p| Path::new(&p.path) == path)
                .and_then(|p| p.attachment.attached_branch())
            && new_branch != parent
        {
            let parent_ref = local_branch_ref(parent);
            let has_parent = d.branches.contains_key(&parent_ref);
            if has_parent && let Some(b) = d.branches.get_mut(&local_branch_ref(new_branch)) {
                b.logical_parent.get_or_insert(parent_ref.clone());
                b.merge_target.get_or_insert(parent_ref);
                if b.fork_frontier.is_empty()
                    && let Some(tip) = b.last_tip.clone().filter(|o| is_valid_hex_oid(o))
                {
                    b.fork_frontier = vec![tip];
                    b.fork_confidence = ForkConfidence::Recorded;
                }
            }
        }
        d.sync_legacy_nodes();
        Ok(())
    })
    .map(|(_, d)| d)
}

/// Refresh a family and recover unfinished intents, returning the committed version.
/// ```no_run
/// use vibe_wt::family::{FamilyStore,reconcile};
/// let store=FamilyStore::new(std::path::Path::new("/repo/.git"));
/// let family=reconcile(&store)?;
/// assert_eq!(family.schema,2);
/// # Ok::<(), vibe_wt::WtError>(())
/// ```
pub fn reconcile(s: &FamilyStore) -> WtResult<FamilyDocument> {
    s.change(|d| {
        overlay(d, inventory::read(&s.common)?, &s.common)?;
        d.pending.retain(|_, p| {
            p.phase = PendingPhase::Partial;
            p.kind == PendingKind::Create || d.nodes.contains_key(&p.node_id)
        });
        Ok(())
    })
    .map(|(_, d)| d)
}

/// Change a physical label without renaming its directory.
/// ```no_run
/// use vibe_wt::family::{FamilyStore, set_place_label};
/// let s = FamilyStore::new(std::path::Path::new("/repo/.git"));
/// set_place_label(&s, "wt0", "work")?;
/// # Ok::<(), vibe_wt::WtError>(())
/// ```
pub fn set_place_label(
    store: &FamilyStore,
    place_id: &str,
    new_label: &str,
) -> WtResult<PlaceRecord> {
    let trimmed = new_label.trim();
    if trimmed.is_empty() || trimmed.contains(['\0', '\n', '\r']) {
        return Err(invalid(
            "place label cannot be empty or contain control characters",
        ));
    }
    store
        .change(|doc| {
            let p = doc
                .places
                .get_mut(place_id)
                .ok_or_else(|| invalid(format!("unknown place {place_id}")))?;
            p.label = trimmed.to_owned();
            let result = p.clone();
            doc.sync_legacy_nodes();
            Ok(result)
        })
        .map(|(p, _)| p)
}

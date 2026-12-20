#![deny(unsafe_code)]
//! Locked branch edits preserve physical identities and independently edited edges.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::WtResult;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, path::Path};

/// Prior incoming edges, restored independently.
/// ```
/// use vibe_wt::family::BranchEdgeSnapshot;
/// ```
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct BranchEdgeSnapshot {
    pub child_full_ref: String,
    pub logical_parent: Option<String>,
    pub merge_target: Option<String>,
}
fn refresh(s: &FamilyStore, d: &mut FamilyDocument) -> WtResult<()> {
    reconcile::overlay(d, inventory::read(&s.common)?, &s.common)
}
fn finish(d: &mut FamilyDocument) -> WtResult<()> {
    d.sync_legacy_nodes();
    d.validate()
}
fn edge(d: &FamilyDocument, key: &str, value: Option<&str>) -> Option<String> {
    value
        .filter(|v| *v != key && d.branches.contains_key(*v))
        .map(str::to_owned)
}
fn children(d: &FamilyDocument, key: &str) -> Vec<BranchEdgeSnapshot> {
    d.branches
        .values()
        .filter(|b| {
            b.logical_parent.as_deref() == Some(key) || b.merge_target.as_deref() == Some(key)
        })
        .map(|b| BranchEdgeSnapshot {
            child_full_ref: b.full_ref.clone(),
            logical_parent: b.logical_parent.clone(),
            merge_target: b.merge_target.clone(),
        })
        .collect()
}
/// Record a created ref after observing the live checkout inventory.
/// ```
/// let _ = vibe_wt::family::record_created_branch;
/// ```
pub fn record_created_branch(
    s: &FamilyStore,
    branch: &str,
    tip_oid: &str,
    parent: Option<&str>,
    target: Option<&str>,
) -> WtResult<BranchRecord> {
    s.change(|d| {
        refresh(s, d)?;
        let key = local_branch_ref(branch);
        let mut b = d.branches.get(&key).cloned().unwrap_or_else(|| {
            BranchRecord::observed(key.clone(), None, BranchHome::Shelved, now_ms())
        });
        b.last_tip = Some(tip_oid.into());
        b.logical_parent = edge(d, &key, parent);
        b.merge_target = edge(d, &key, target);
        b.fork_frontier = vec![tip_oid.into()];
        b.fork_confidence = ForkConfidence::Recorded;
        b.shelf_id = None;
        b.updated_at_ms = now_ms();
        d.branches.insert(key, b.clone());
        finish(d)?;
        Ok(b)
    })
    .map(|(r, _)| r)
}
/// Migrate the record before observing the renamed Git ref.
/// ```
/// let _ = vibe_wt::family::record_renamed_branch;
/// ```
pub fn record_renamed_branch(
    s: &FamilyStore,
    old: &str,
    new: &str,
) -> WtResult<(BranchRecord, BranchRecord, Vec<BranchEdgeSnapshot>)> {
    let d = s.read()?;
    let key = local_branch_ref(old);
    let before = d
        .branches
        .get(&key)
        .ok_or_else(|| invalid("missing renamed branch"))?;
    record_renamed_branch_idempotent(s, old, new, before, &children(&d, &key))
}
/// Recover a rename even after another observation discovered the new ref.
/// ```
/// let _ = vibe_wt::family::record_renamed_branch_idempotent;
/// ```
pub fn record_renamed_branch_idempotent(
    s: &FamilyStore,
    old: &str,
    new: &str,
    fallback: &BranchRecord,
    prior: &[BranchEdgeSnapshot],
) -> WtResult<(BranchRecord, BranchRecord, Vec<BranchEdgeSnapshot>)> {
    s.change(|d| {
        let (old_key, new_key) = (local_branch_ref(old), local_branch_ref(new));
        let snaps = if d.branches.contains_key(&old_key) {
            children(d, &old_key)
        } else {
            prior.to_vec()
        };
        let removed = d.branches.remove(&old_key);
        let before = removed.clone().unwrap_or_else(|| fallback.clone());
        let mut b = removed
            .or_else(|| d.branches.get(&new_key).cloned())
            .unwrap_or_else(|| fallback.clone());
        b.full_ref = new_key.clone();
        b.name = new.into();
        b.logical_parent = edge(d, &new_key, before.logical_parent.as_deref());
        b.merge_target = edge(d, &new_key, before.merge_target.as_deref());
        b.fork_frontier = before.fork_frontier.clone();
        b.fork_confidence = before.fork_confidence.clone();
        b.shelf_id = b.shelf_id.or_else(|| before.shelf_id.clone());
        b.remote_cache = b.remote_cache.or_else(|| before.remote_cache.clone());
        d.branches.insert(new_key.clone(), b);
        for p in d.places.values_mut() {
            match &mut p.attachment {
                PlaceAttachment::Attached { branch } | PlaceAttachment::Unborn { branch }
                    if branch == old =>
                {
                    *branch = new.into();
                    if let Some(c) = &mut p.head_cursor {
                        c.attached_branch = Some(new.into());
                    }
                }
                _ => (),
            }
        }
        for (k, b) in &mut d.branches {
            if k == &new_key {
                continue;
            }
            let snap = snaps.iter().find(|e| &e.child_full_ref == k);
            if b.logical_parent.as_deref() == Some(&old_key)
                || snap.is_some_and(|e| e.logical_parent.as_deref() == Some(&old_key))
            {
                b.logical_parent = Some(new_key.clone());
            }
            if b.merge_target.as_deref() == Some(&old_key)
                || snap.is_some_and(|e| e.merge_target.as_deref() == Some(&old_key))
            {
                b.merge_target = Some(new_key.clone());
            }
        }
        refresh(s, d)?;
        finish(d)?;
        Ok((
            before,
            d.branches
                .get(&new_key)
                .cloned()
                .ok_or_else(|| invalid("renamed ref disappeared"))?,
            snaps,
        ))
    })
    .map(|(r, _)| r)
}
/// Remove metadata and repair only incoming edges.
/// ```
/// let _ = vibe_wt::family::record_deleted_branch;
/// ```
pub fn record_deleted_branch(
    s: &FamilyStore,
    name: &str,
) -> WtResult<(Option<BranchRecord>, Vec<BranchEdgeSnapshot>)> {
    s.change(|d| {
        let key = local_branch_ref(name);
        let snaps = children(d, &key);
        let old = d.branches.remove(&key);
        reconcile_branches::repair_incoming_branch_edges(
            &mut d.branches,
            &key,
            old.as_ref().and_then(|b| b.logical_parent.as_deref()),
            old.as_ref()
                .and_then(|b| b.merge_target.as_deref().or(b.logical_parent.as_deref())),
        );
        finish(d)?;
        Ok((old, snaps))
    })
    .map(|(r, _)| r)
}
/// Edit lineage under the family revision lock.
/// ```
/// let _ = vibe_wt::family::record_branch_target_or_adopt;
/// ```
pub fn record_branch_target_or_adopt(
    s: &FamilyStore,
    key: &str,
    parent: Option<Option<String>>,
    target: Option<Option<String>>,
    frontier: Option<(Vec<String>, ForkConfidence)>,
) -> WtResult<(BranchRecord, BranchRecord)> {
    s.change(|d| {
        refresh(s, d)?;
        let before = d
            .branches
            .get(key)
            .cloned()
            .ok_or_else(|| invalid(format!("unknown branch {key}")))?;
        if matches!(before.home, BranchHome::RemoteOnly { .. }) {
            return Err(invalid("cannot mutate lineage of remote-only branch"));
        }
        for e in [&parent, &target].into_iter().flatten().flatten() {
            if e == key || !d.branches.contains_key(e) {
                return Err(invalid("dangling or self branch edge"));
            }
        }
        let mut after = before.clone();
        if let Some(v) = parent {
            after.logical_parent = v;
        }
        if let Some(v) = target {
            after.merge_target = v;
        }
        if let Some((v, c)) = frontier {
            after.fork_frontier = v;
            after.fork_confidence = c;
        }
        after.updated_at_ms = now_ms();
        d.branches.insert(key.into(), after.clone());
        finish(d)?;
        Ok((before, after))
    })
    .map(|(r, _)| r)
}
/// Publish a branch attachment without changing physical place ownership.
/// ```
/// let _ = vibe_wt::family::record_in_place_switch;
/// ```
pub fn record_in_place_switch(
    s: &FamilyStore,
    path: &Path,
    new: &str,
    oid: &str,
    old: Option<&str>,
    source_shelf: Option<String>,
    target_shelf: Option<String>,
    parent: Option<&str>,
    base: Option<&str>,
) -> WtResult<(PlaceRecord, Option<BranchRecord>, BranchRecord)> {
    s.change(|d| {
        refresh(s, d)?;
        let canonical = crate::canonicalize_with_parents(path);
        let p = d
            .places
            .values_mut()
            .find(|p| Path::new(&p.path) == canonical)
            .ok_or_else(|| invalid("place disappeared"))?;
        p.attachment = PlaceAttachment::Attached { branch: new.into() };
        p.head_cursor = Some(HeadCursor {
            head_oid: Some(oid.into()),
            attached_branch: Some(new.into()),
            reflog_tip_entry: None,
        });
        let place = p.clone();
        let before = old
            .filter(|b| *b != new)
            .and_then(|b| d.branches.get_mut(&local_branch_ref(b)))
            .map(|b| {
                let before = b.clone();
                b.home = BranchHome::Deferred {
                    place_id: place.id.clone(),
                };
                b.shelf_id = source_shelf;
                before
            });
        let key = local_branch_ref(new);
        let parent = edge(d, &key, parent);
        let b = d.branches.entry(key.clone()).or_insert_with(|| {
            BranchRecord::observed(key, Some(oid.into()), BranchHome::Shelved, now_ms())
        });
        b.home = BranchHome::Active {
            place_id: place.id.clone(),
        };
        b.last_tip = Some(oid.into());
        b.shelf_id = target_shelf;
        if let Some(base) = base {
            b.logical_parent = parent.clone();
            b.merge_target = parent;
            b.fork_frontier = vec![base.into()];
            b.fork_confidence = ForkConfidence::Recorded;
        }
        b.updated_at_ms = now_ms();
        let after = b.clone();
        finish(d)?;
        Ok((place, before, after))
    })
    .and_then(|(r, _)| {
        crate::git_client::reanchor::refresh_checkout(path)?;
        Ok(r)
    })
}
/// Restore independent records and rewrite inverse rename edges field by field.
/// ```
/// let _ = vibe_wt::family::restore_branch_undo_state;
/// ```
pub fn restore_branch_undo_state(
    s: &FamilyStore,
    records: &[BranchRecord],
    remove: &[String],
    snaps: &[BranchEdgeSnapshot],
    rewrite: Option<(&str, &str)>,
    place: Option<(&str, PlaceAttachment, Option<HeadCursor>)>,
) -> WtResult<()> {
    s.change(|d| {
        let restored: BTreeSet<_> = records.iter().map(|r| r.full_ref.as_str()).collect();
        for r in records {
            d.branches.insert(r.full_ref.clone(), r.clone());
        }
        let keys: BTreeSet<_> = d.branches.keys().cloned().collect();
        for snap in snaps {
            if let Some(b) = d.branches.get_mut(&snap.child_full_ref) {
                let usable =
                    |k: &str| k != snap.child_full_ref && restored.contains(k) && keys.contains(k);
                if snap.logical_parent.as_deref().is_some_and(usable) {
                    b.logical_parent = snap.logical_parent.clone();
                }
                if snap.merge_target.as_deref().is_some_and(usable) {
                    b.merge_target = snap.merge_target.clone();
                }
            }
        }
        if let Some((from, to)) = rewrite {
            for (k, b) in &mut d.branches {
                if k == from || k == to {
                    continue;
                }
                if b.logical_parent.as_deref() == Some(from) {
                    b.logical_parent = Some(to.into());
                }
                if b.merge_target.as_deref() == Some(from) {
                    b.merge_target = Some(to.into());
                }
            }
        }
        for k in remove {
            d.branches.remove(k);
        }
        if let Some((id, attachment, cursor)) = place {
            let p = d
                .places
                .get_mut(id)
                .ok_or_else(|| invalid("place disappeared"))?;
            p.attachment = attachment;
            p.head_cursor = cursor;
        }
        finish(d)
    })
    .map(|_| ())
}
/// Restore this attempt's rollback snapshot, distinct from historical undo state.
/// ```
/// let _ = vibe_wt::family::restore_in_place_rollback_family_state;
/// ```
pub fn restore_in_place_rollback_family_state(
    s: &FamilyStore,
    id: &str,
    attachment: PlaceAttachment,
    cursor: Option<HeadCursor>,
    from: Option<&BranchRecord>,
    to: Option<&BranchRecord>,
    retained: Option<&str>,
    remove: Option<&str>,
) -> WtResult<()> {
    s.change(|d| {
        refresh(s, d)?;
        let p = d
            .places
            .get_mut(id)
            .ok_or_else(|| invalid("place disappeared"))?;
        p.attachment = attachment;
        p.head_cursor = cursor;
        if let Some(k) = remove {
            d.branches.remove(k);
        }
        if let Some(b) = from {
            d.branches.insert(
                b.full_ref.clone(),
                BranchRecord {
                    home: BranchHome::Active {
                        place_id: id.into(),
                    },
                    shelf_id: None,
                    ..b.clone()
                },
            );
        }
        if let Some(b) = to {
            d.branches.insert(
                b.full_ref.clone(),
                BranchRecord {
                    shelf_id: retained.map(str::to_owned).or_else(|| b.shelf_id.clone()),
                    ..b.clone()
                },
            );
        }
        finish(d)
    })
    .map(|_| ())
}

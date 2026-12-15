//! Standalone inverses preserve unrelated branch edits and resumable rename states.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::ops_merge::resolve_ref_commit;
use crate::ops_remove::branch_delete::delete_proven;
use crate::{family::*, ops_journal::branch_payload::*};
use std::fs;
fn lineage(a: &BranchRecord, b: &BranchRecord) -> bool {
    a.logical_parent == b.logical_parent
        && a.merge_target == b.merge_target
        && a.fork_frontier == b.fork_frontier
        && a.fork_confidence == b.fork_confidence
}
fn shelf_free(repo: &RepoContext, name: &str, d: &FamilyDocument) -> WtResult<()> {
    if d.branches
        .get(&local_branch_ref(name))
        .and_then(|b| b.shelf_id.as_ref())
        .is_some()
    {
        return Err(err("branch carries a shelf"));
    }
    let s = crate::ShelfStore::new(&repo.git_common_dir);
    match fs::read_dir(s.shelves_dir()) {
        Ok(items) => {
            for item in items {
                let item = item.map_err(err)?;
                let sid = item
                    .file_name()
                    .into_string()
                    .map_err(|_| err("invalid shelf ID"))?;
                if !sid.starts_with(".staging-") && s.read_manifest(&sid)?.branch == name {
                    return Err(err("branch carries a shelf"));
                }
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(e) => return Err(err(e)),
    }
    Ok(())
}
fn verify_rename(
    d: &FamilyDocument,
    old: &str,
    new: &str,
    before: &BranchRecord,
    edges: &[BranchEdgeSnapshot],
) -> WtResult<BranchRecord> {
    let b = d
        .branches
        .get(new)
        .ok_or_else(|| err("missing renamed record"))?;
    if b.logical_parent != before.logical_parent || b.merge_target != before.merge_target {
        return Err(err(format!(
            "cannot undo branch rename: `{}` lineage changed since rename",
            b.name
        )));
    }
    for snap in edges {
        if let Some(c) = d.branches.get(&snap.child_full_ref) {
            if (snap.logical_parent.as_deref() == Some(old)
                && c.logical_parent.as_deref() != Some(new))
                || (snap.merge_target.as_deref() == Some(old)
                    && c.merge_target.as_deref() != Some(new))
            {
                return Err(err(format!(
                    "cannot undo branch rename: child `{}` lineage changed since rename",
                    c.name
                )));
            }
        }
    }
    Ok(b.clone())
}
fn rename(
    repo: &RepoContext,
    s: &FamilyStore,
    paths: &Paths,
    p: &BranchUndoPayload,
    dry: bool,
) -> WtResult<()> {
    let BranchUndoPayload::Rename {
        old_branch: old,
        new_branch: new,
        before_record: before,
        prior_child_edges: edges,
        attached_place_id: id,
        ..
    } = p
    else {
        return Err(err("wrong rename payload"));
    };
    let (a, b) = (local_branch_ref(old), local_branch_ref(new));
    let raw = s.read()?;
    let (ga, gb) = (resolve_ref_commit(repo, &a)?, resolve_ref_commit(repo, &b)?);
    let (cur, oid, fresh) = match (ga, gb) {
        (None, Some(oid)) => (
            verify_rename(&overlay_live_inventory(s)?, &a, &b, before, edges)?,
            oid,
            true,
        ),
        (Some(oid), None) if raw.branches.contains_key(&b) && !raw.branches.contains_key(&a) => {
            (verify_rename(&raw, &a, &b, before, edges)?, oid, false)
        }
        (Some(_), None) if raw.branches.contains_key(&a) && !raw.branches.contains_key(&b) => {
            let old = &raw.branches[&a];
            if old.logical_parent == before.logical_parent
                && old.merge_target == before.merge_target
            {
                return Ok(());
            }
            return Err(err(format!(
                "cannot undo branch rename: `{}` already exists",
                old.name
            )));
        }
        (Some(_), _) => {
            return Err(err(format!(
                "cannot undo branch rename: `{old}` already exists"
            )));
        }
        _ => {
            return Err(err(format!(
                "cannot undo branch rename: `{new}` does not exist"
            )));
        }
    };
    let path = crate::ops_branch::checkout(repo, &[if fresh { new } else { old }])?;
    if let Some(p) = &path {
        let expected = id
            .as_ref()
            .and_then(|id| raw.places.get(id))
            .map(|p| Path::new(&p.path));
        if expected != Some(p.as_path()) && !paths.contains(&canonicalize_with_parents(p)) {
            return Err(err("renamed branch checkout changed"));
        }
    }
    if dry {
        return Ok(());
    }
    if fresh {
        repo.git_checked(
            path.as_deref().unwrap_or(&repo.git_common_dir),
            &["branch", "-m", new, old],
        )?;
    }
    let restored = BranchRecord {
        full_ref: a.clone(),
        name: old.clone(),
        last_tip: Some(oid.clone()),
        updated_at_ms: chrono::Utc::now().timestamp_millis() as u64,
        ..cur
    };
    let update = id.as_deref().map(|id| {
        (
            id,
            PlaceAttachment::Attached {
                branch: old.clone(),
            },
            Some(HeadCursor {
                head_oid: Some(oid),
                attached_branch: Some(old.clone()),
                reflog_tip_entry: None,
            }),
        )
    });
    restore_branch_undo_state(s, &[restored], &[b.clone()], &[], Some((&b, &a)), update)
}
pub(super) fn undo(
    repo: &RepoContext,
    _: &WtEnv,
    paths: &Paths,
    e: &JournalEntry,
    lock: Option<&JournalLockGuard>,
    dry: bool,
    r: &mut UndoReport,
) -> WtResult<()> {
    let c = &repo.git_common_dir;
    let s = FamilyStore::new(c);
    let p = e
        .branch_payload
        .as_ref()
        .ok_or_else(|| err("missing branch inverse"))?;
    match p {
        BranchUndoPayload::Create {
            branch,
            created_oid,
        } => {
            let key = local_branch_ref(branch);
            let live = resolve_ref_commit(repo, &key)?;
            if live.as_deref().is_some_and(|o| o != created_oid) {
                return Err(err(format!(
                    "cannot undo branch creation: `{branch}` advanced from {created_oid} to {}",
                    live.as_deref().unwrap_or("unknown")
                )));
            }
            crate::ops_branch::unoccupied(repo, branch)?;
            shelf_free(repo, branch, &s.read()?)?;
            if live.is_none()
                && !backup_refs::list_all_backup_refs(repo)?.iter().any(|b| {
                    b.branch_hint.as_deref() == Some(branch)
                        && b.oid == *created_oid
                        && b.layout == backup_refs::BackupRefLayout::Unified
                })
            {
                return Err(err(
                    "cannot undo branch creation: missing ref and recovery backup",
                ));
            }
            if !dry {
                if live.is_some() {
                    backup_refs::create_unified_backup_ref_at_common(c, branch, created_oid)?;
                    delete_proven(repo, branch, created_oid)?;
                }
                record_deleted_branch(&s, branch)?;
            }
        }
        BranchUndoPayload::Rename { .. } => rename(repo, &s, paths, p, dry)?,
        BranchUndoPayload::Delete {
            branch,
            tip_oid,
            before_record,
            prior_child_edges,
            ..
        } => {
            checkouts::commit(repo, tip_oid)?;
            let key = local_branch_ref(branch);
            let live = resolve_ref_commit(repo, &key)?;
            if live.as_deref().is_some_and(|o| o != tip_oid) {
                return Err(err(format!(
                    "cannot undo branch deletion: `{branch}` already exists at {}",
                    live.as_deref().unwrap_or("unknown")
                )));
            }
            let d = s.read()?;
            let mut b = before_record.clone().unwrap_or(BranchRecord {
                full_ref: key.clone(),
                name: branch.clone(),
                last_tip: Some(tip_oid.clone()),
                logical_parent: None,
                merge_target: None,
                fork_frontier: vec![],
                fork_confidence: ForkConfidence::Unknown,
                home: BranchHome::Shelved,
                shelf_id: None,
                remote_cache: None,
                updated_at_ms: 0,
            });
            b.home = match &b.home {
                BranchHome::Deferred { place_id } if d.places.contains_key(place_id) => {
                    b.home.clone()
                }
                _ => BranchHome::Shelved,
            };
            if let Some(sid) = &b.shelf_id
                && !crate::ShelfStore::new(c).shelves_dir().join(sid).exists()
            {
                b.shelf_id = None;
            }
            if !dry {
                if live.is_none() {
                    repo.git_checked(c, &["update-ref", "--no-deref", &key, tip_oid, ""])?;
                }
                restore_branch_undo_state(&s, &[b], &[], prior_child_edges, None, None)?;
            }
            r.restored_branches.push(branch.clone());
        }
        BranchUndoPayload::Metadata {
            branch_full_ref: key,
            before_record: before,
            after_record: after,
        } => {
            let mut d = overlay_live_inventory(&s)?;
            let cur = d
                .branches
                .get(key)
                .cloned()
                .ok_or_else(|| err("branch no longer exists"))?;
            if !lineage(&cur, before) && !lineage(&cur, after) {
                return Err(err(format!(
                    "cannot undo branch lineage edit: `{key}` lineage changed since operation"
                )));
            }
            let restored = BranchRecord {
                logical_parent: before.logical_parent.clone(),
                merge_target: before.merge_target.clone(),
                fork_frontier: before.fork_frontier.clone(),
                fork_confidence: before.fork_confidence.clone(),
                ..cur
            };
            d.branches.insert(key.clone(), restored.clone());
            d.validate()?;
            if !dry {
                restore_branch_undo_state(&s, &[restored], &[], &[], None, None)?;
            }
        }
        _ => return Err(err("wrong branch inverse")),
    }
    if let Some(lock) = lock {
        stamp(c, lock, e)?;
    }
    Ok(())
}

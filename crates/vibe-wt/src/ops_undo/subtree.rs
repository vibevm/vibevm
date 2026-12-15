//! Resumable subtree inverse; every destructive phase has durable intent.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::{family::*, ops_remove::gates};

/// Deterministic interruption windows for real repository recovery tests.
/// ```
/// let _ = vibe_wt::SubtreeUndoFailpoint::None;
/// ```
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq)]
pub enum SubtreeUndoFailpoint {
    #[default]
    None,
    AfterDirtyCaptureClear,
    AfterDirtyRefRewind,
    AfterWorktreeRemoveBeforePersist,
    AfterWorktreeRemoveBeforeSlotRelease,
    AfterFirstCopyDeletion,
    AfterMoveRefCas,
    BeforeFamilyPublish,
    BeforeJournalStamp,
    AfterJournalStampBeforeMarkerPersist,
    AfterMarkerPersistBeforeClear,
}
use SubtreeUndoFailpoint as F;
fn stop(fp: SubtreeUndoFailpoint, at: SubtreeUndoFailpoint) -> WtResult<()> {
    if fp == at {
        return Err(err(format!("subtree undo interrupted at {at:?}")));
    }
    Ok(())
}
fn save(c: &Path, m: &PendingSubtreeUndoMarker, dry: bool) -> WtResult<()> {
    if dry {
        Ok(())
    } else {
        write_pending_subtree_undo(c, m)
    }
}
fn checkout(repo: &RepoContext, paths: &Paths, p: &Path, b: &str) -> WtResult<()> {
    let p = canonicalize_with_parents(p);
    if !paths.contains(&p)
        || !repo
            .list_worktrees()?
            .iter()
            .any(|w| canonicalize_with_parents(&w.path) == p && w.branch.as_deref() == Some(b))
    {
        return Err(err("checkout registration changed"));
    }
    let admin = if gates::is_main_worktree(repo, &p) {
        let admin = gates::resolve_worktree_git_dir(repo, &p)?;
        if admin != canonicalize_with_parents(&repo.git_common_dir) {
            return Err(err("primary checkout ownership changed"));
        }
        admin
    } else {
        gates::verify_ownership_backlink(repo, &p)?.wt_admin_dir
    };
    if gates::git_operation_in_progress(&admin).is_some()
        || repo.git_checked(&p, &["symbolic-ref", "-q", "HEAD"])? != local_branch_ref(b)
    {
        return Err(err("checkout branch changed or Git operation pending"));
    }
    Ok(())
}
fn clean(repo: &RepoContext, p: &Path) -> WtResult<()> {
    if !gates::dirty_files_porcelain_z(repo, p)?.is_empty() {
        return Err(err("dirty subtree checkout"));
    }
    Ok(())
}
fn tree(repo: &RepoContext, oid: &str) -> WtResult<String> {
    repo.git_checked(
        &repo.git_common_dir,
        &["rev-parse", &format!("{oid}^{{tree}}")],
    )
}
fn index_is(repo: &RepoContext, p: &Path, tree: &str, dry: bool) -> WtResult<bool> {
    if dry {
        // Unlike write-tree, this never writes a cache-tree extension or tree object.
        Ok(repo
            .git(p, &["diff-index", "--cached", "--quiet", tree, "--"])?
            .success)
    } else {
        Ok(repo.git_checked(p, &["write-tree"])? == tree)
    }
}
fn sync_attached(
    repo: &RepoContext,
    paths: &Paths,
    p: &Path,
    b: &SubtreeBranchMoveUndo,
    dry: bool,
    final_only: bool,
) -> WtResult<()> {
    checkout(repo, paths, p, &b.branch)?;
    if b.restored_dirty_fingerprint.is_some() {
        return Ok(());
    }
    let before = tree(repo, &b.before_oid)?;
    let after = tree(repo, &b.after_oid)?;
    let done = index_is(repo, p, &before, dry)?;
    if !done && (final_only || !index_is(repo, p, &after, dry)?) {
        return Err(err("diverged index"));
    }
    if !repo.git(p, &["diff-files", "--quiet"])?.success {
        return Err(err("dirty interrupted checkout"));
    }
    if !done {
        crate::ops_advance::obstruction::check_target_worktree_obstructions(
            repo,
            p,
            &b.after_oid,
            &b.before_oid,
        )?;
        if !dry {
            sync_tree(repo, p, &b.after_oid, &b.before_oid)?;
        }
    }
    Ok(())
}
fn copy_checkout(
    repo: &RepoContext,
    paths: &Paths,
    b: &SubtreeCopiedBranchUndo,
    p: &Path,
) -> WtResult<()> {
    checkout(repo, paths, p, &b.branch)?;
    if checkouts::tip(repo, &b.branch)?.as_deref() != Some(&b.created_oid) {
        return Err(err("copied branch diverged"));
    }
    if gates::is_main_worktree(repo, p) {
        return Err(err("cannot remove primary checkout"));
    }
    clean(repo, p)?;
    super::subtree_own::ignored(repo, p)
}
fn preflight(repo: &RepoContext, paths: &Paths, payload: &SubtreeUndoPayload) -> WtResult<()> {
    match payload {
        SubtreeUndoPayload::Copy { copied, .. } => {
            for b in copied {
                if checkouts::tip(repo, &b.branch)?.as_deref() != Some(&b.created_oid) {
                    return Err(err("copied branch diverged"));
                }
                let attached =
                    checkouts::open(repo, &b.branch)?.map(|p| canonicalize_with_parents(&p));
                if attached
                    != b.worktree_path
                        .as_ref()
                        .map(|p| canonicalize_with_parents(p))
                {
                    return Err(err("copied checkout attachment changed"));
                }
                if let Some(p) = &b.worktree_path {
                    copy_checkout(repo, paths, b, p)?;
                }
            }
        }
        SubtreeUndoPayload::Move {
            moved_branches,
            moved_places,
            ..
        } => {
            for b in moved_branches {
                checkouts::commit(repo, &b.before_oid)?;
                if checkouts::tip(repo, &b.branch)?.as_deref() != Some(&b.after_oid) {
                    return Err(err("moved branch diverged"));
                }
                if let Some(p) = checkouts::open(repo, &b.branch)? {
                    checkout(repo, paths, &p, &b.branch)?;
                    if !super::subtree_own::preflight(repo, &p, b)? && b.before_oid != b.after_oid {
                        clean(repo, &p)?;
                    }
                    // Validation only: never synchronize a fresh preflight.
                    sync_attached(repo, paths, &p, b, true, false)?;
                }
            }
            let d = FamilyStore::new(&repo.git_common_dir).read()?;
            for edge in moved_places {
                if need(d.places.get(&edge.place_id))?.parent_place != edge.after_parent_place {
                    return Err(err("place parent changed"));
                }
            }
        }
    }
    Ok(())
}
fn copy_worktree(
    repo: &RepoContext,
    paths: &Paths,
    b: &SubtreeCopiedBranchUndo,
    m: &mut PendingSubtreeUndoMarker,
    dry: bool,
    fp: SubtreeUndoFailpoint,
) -> WtResult<()> {
    let Some(raw) = &b.worktree_path else {
        return Ok(());
    };
    let p = canonicalize_with_parents(raw);
    let c = &repo.git_common_dir;
    let registered = repo
        .list_worktrees()?
        .iter()
        .any(|w| canonicalize_with_parents(&w.path) == p);
    let exists = std::fs::symlink_metadata(&p).is_ok();
    if m.completed_worktrees.contains(&p) {
        if exists || registered {
            return Err(err("completed worktree replaced or re-registered"));
        }
        return Ok(());
    }
    let removed = !exists && !registered;
    if removed {
        if m.in_flight_worktree.as_ref() != Some(&p) && !m.removed_worktrees.contains(&p) {
            return Err(err("worktree vanished without persisted intent"));
        }
    } else {
        if !exists || !registered || m.removed_worktrees.contains(&p) {
            return Err(err("worktree removal drift"));
        }
        copy_checkout(repo, paths, b, &p)?;
        if gates::find_nested_worktree(&p, &repo.list_worktrees()?).is_some() {
            return Err(err("nested worktree still present"));
        }
        m.in_flight_worktree = Some(p.clone());
        save(c, m, dry)?;
        if !dry {
            repo.git_checked(
                c,
                &[
                    "worktree",
                    "remove",
                    p.to_str().ok_or_else(|| err("non-UTF8 path"))?,
                ],
            )?;
            stop(fp, F::AfterWorktreeRemoveBeforePersist)?;
        }
        m.removed_worktrees.insert(p.clone());
        save(c, m, dry)?;
    }
    let alloc = SlotAllocator::new(c, &repo.repo_name, 100);
    let slots = if dry {
        alloc.list_unlocked()?
    } else {
        alloc.list()?
    };
    if slots
        .iter()
        .any(|r| Some(r.slot) == b.slot && canonicalize_with_parents(&r.path) != p)
    {
        return Err(err("subtree slot now belongs to unrelated path"));
    }
    if !dry {
        stop(fp, F::AfterWorktreeRemoveBeforeSlotRelease)?;
        alloc.release(&p)?;
    }
    m.removed_worktrees.insert(p.clone());
    m.completed_worktrees.insert(p);
    m.in_flight_worktree = None;
    save(c, m, dry)
}
fn copy_refs(
    repo: &RepoContext,
    copied: &[SubtreeCopiedBranchUndo],
    m: &mut PendingSubtreeUndoMarker,
    dry: bool,
    fp: SubtreeUndoFailpoint,
) -> WtResult<()> {
    let c = &repo.git_common_dir;
    for b in copied.iter().rev() {
        let cur = checkouts::tip(repo, &b.branch)?;
        if cur.is_none() {
            if !m.completed_refs.contains(&b.branch) && m.in_flight_ref.as_ref() != Some(&b.branch)
            {
                return Err(err("copied ref vanished without persisted intent"));
            }
        } else {
            if m.completed_refs.contains(&b.branch) || cur.as_deref() != Some(&b.created_oid) {
                return Err(err("copied branch diverged"));
            }
            if checkouts::open(repo, &b.branch)?.is_some() && !dry {
                return Err(err("copied branch still checked out"));
            }
            m.in_flight_ref = Some(b.branch.clone());
            save(c, m, dry)?;
            if !dry {
                repo.git_checked(
                    c,
                    &[
                        "update-ref",
                        "--no-deref",
                        "-d",
                        &local_branch_ref(&b.branch),
                        &b.created_oid,
                    ],
                )?;
            }
        }
        m.completed_refs.insert(b.branch.clone());
        m.in_flight_ref = None;
        save(c, m, dry)?;
        if cur.is_some() && !dry {
            stop(fp, F::AfterFirstCopyDeletion)?;
        }
    }
    Ok(())
}
fn move_refs(
    repo: &RepoContext,
    paths: &Paths,
    branches: &[SubtreeBranchMoveUndo],
    m: &mut PendingSubtreeUndoMarker,
    dry: bool,
    fp: SubtreeUndoFailpoint,
) -> WtResult<()> {
    let c = &repo.git_common_dir;
    for b in branches {
        if b.restored_dirty_fingerprint.is_some() {
            let p = checkouts::open(repo, &b.branch)?
                .ok_or_else(|| err("dirty undo checkout missing"))?;
            checkout(repo, paths, &p, &b.branch)?;
            super::subtree_own::rewind(repo, b, &p, m, dry, fp)?;
            continue;
        }
        let cur = checkouts::tip(repo, &b.branch)?;
        let p = checkouts::open(repo, &b.branch)?;
        let completed = m.completed_refs.contains(&b.branch);
        let before = cur.as_deref() == Some(&b.before_oid);
        let unchanged = b.before_oid == b.after_oid;
        let resumed =
            before && (unchanged || completed || m.in_flight_ref.as_ref() == Some(&b.branch));
        if resumed {
            if let Some(p) = &p {
                sync_attached(repo, paths, p, b, dry, unchanged)?;
            }
        } else if !completed && !unchanged && cur.as_deref() == Some(&b.after_oid) {
            if let Some(p) = &p {
                checkout(repo, paths, p, &b.branch)?;
                clean(repo, p)?;
                sync_attached(repo, paths, p, b, true, false)?;
            }
            m.in_flight_ref = Some(b.branch.clone());
            save(c, m, dry)?;
            if !dry {
                checkouts::cas(repo, &b.branch, &b.after_oid, &b.before_oid)?;
                if let Some(p) = &p
                    && let Err(e) = sync_attached(repo, paths, p, b, false, false)
                {
                    if checkouts::cas(repo, &b.branch, &b.before_oid, &b.after_oid).is_ok() {
                        m.in_flight_ref = None;
                        save(c, m, false)?;
                    }
                    return Err(e);
                }
            }
        } else {
            return Err(err(format!("moved branch {} diverged", b.branch)));
        }
        m.completed_refs.insert(b.branch.clone());
        m.in_flight_ref = None;
        save(c, m, dry)?;
        if !resumed && !dry {
            stop(fp, F::AfterMoveRefCas)?;
        }
    }
    Ok(())
}
fn family_edit(d: &mut FamilyDocument, payload: &SubtreeUndoPayload, verify: bool) -> WtResult<()> {
    match payload {
        SubtreeUndoPayload::Copy { copied, .. } => {
            let ids: BTreeSet<_> = copied.iter().filter_map(|b| b.place_id.clone()).collect();
            let refs: BTreeSet<_> = copied.iter().map(|b| local_branch_ref(&b.branch)).collect();
            if verify {
                if ids.iter().any(|id| d.places.contains_key(id))
                    || refs.iter().any(|b| d.branches.contains_key(b))
                {
                    return Err(err("copied family records remain"));
                }
            } else {
                let old = d.places.clone();
                d.places.retain(|id, p| {
                    !ids.contains(id)
                        && !copied.iter().any(|b| {
                            b.worktree_path
                                .as_ref()
                                .is_some_and(|x| canonicalize_with_parents(x) == Path::new(&p.path))
                        })
                });
                for p in d.places.values_mut() {
                    while p.parent_place.as_ref().is_some_and(|id| ids.contains(id)) {
                        p.parent_place = p
                            .parent_place
                            .as_ref()
                            .and_then(|id| old.get(id))
                            .and_then(|p| p.parent_place.clone());
                    }
                }
                d.branches.retain(|key, _| !refs.contains(key));
                for b in d.branches.values_mut() {
                    if b.logical_parent.as_ref().is_some_and(|r| refs.contains(r)) {
                        b.logical_parent = None;
                    }
                    if b.merge_target.as_ref().is_some_and(|r| refs.contains(r)) {
                        b.merge_target = None;
                    }
                }
            }
        }
        SubtreeUndoPayload::Move {
            moved_branches,
            moved_places,
            ..
        } => {
            for e in moved_places {
                let p = d
                    .places
                    .get_mut(&e.place_id)
                    .ok_or_else(|| err("missing moved place"))?;
                if p.parent_place != e.before_parent_place
                    && (verify || p.parent_place != e.after_parent_place)
                {
                    return Err(err("place parent changed"));
                }
                p.parent_place = e.before_parent_place.clone();
            }
            for b in moved_branches {
                let record = d
                    .branches
                    .get_mut(&local_branch_ref(&b.branch))
                    .ok_or_else(|| err("missing moved branch record"))?;
                if verify
                    && (record.logical_parent != b.before_logical_parent
                        || record.merge_target != b.before_merge_target
                        || record.fork_frontier != b.before_fork_frontier
                        || b.before_fork_confidence
                            .as_ref()
                            .is_some_and(|c| &record.fork_confidence != c))
                {
                    return Err(err("restored branch lineage drift"));
                }
                record.logical_parent = b.before_logical_parent.clone();
                record.merge_target = b.before_merge_target.clone();
                record.fork_frontier = b.before_fork_frontier.clone();
                if let Some(c) = &b.before_fork_confidence {
                    record.fork_confidence = c.clone();
                }
                record.last_tip = Some(b.before_oid.clone());
            }
        }
    }
    d.sync_legacy_nodes();
    d.validate()
}
fn final_state(
    repo: &RepoContext,
    paths: &Paths,
    payload: &SubtreeUndoPayload,
    dry: bool,
) -> WtResult<()> {
    match payload {
        SubtreeUndoPayload::Copy { copied, .. } => {
            for b in copied {
                if checkouts::tip(repo, &b.branch)?.is_some()
                    || checkouts::open(repo, &b.branch)?.is_some()
                {
                    return Err(err("deleted copy ref reappeared"));
                }
                if let Some(p) = &b.worktree_path {
                    if std::fs::symlink_metadata(p).is_ok()
                        || repo.list_worktrees()?.iter().any(|w| {
                            canonicalize_with_parents(&w.path) == canonicalize_with_parents(p)
                        })
                    {
                        return Err(err("deleted copy checkout reappeared"));
                    }
                    if SlotAllocator::new(&repo.git_common_dir, &repo.repo_name, 100)
                        .list_unlocked()?
                        .iter()
                        .any(|r| r.path == canonicalize_with_parents(p))
                    {
                        return Err(err("copied slot remains allocated"));
                    }
                }
            }
        }
        SubtreeUndoPayload::Move { moved_branches, .. } => {
            for b in moved_branches {
                if checkouts::tip(repo, &b.branch)?.as_deref() != Some(&b.before_oid) {
                    return Err(err("restored move ref diverged"));
                }
                if let Some(p) = checkouts::open(repo, &b.branch)? {
                    sync_attached(repo, paths, &p, b, dry, true)?;
                }
            }
        }
    }
    family_edit(
        &mut FamilyStore::new(&repo.git_common_dir).read()?,
        payload,
        true,
    )
}
pub(super) fn undo_subtree(
    repo: &RepoContext,
    paths: &Paths,
    e: &JournalEntry,
    lock: Option<&JournalLockGuard>,
    dry: bool,
    fp: SubtreeUndoFailpoint,
) -> WtResult<()> {
    let c = &repo.git_common_dir;
    let payload = need(e.subtree_payload.as_ref())?;
    let kind = match (&e.verb, payload) {
        (SubtreeCopy, SubtreeUndoPayload::Copy { .. }) => SubtreeUndoRecoveryKind::Copy,
        (SubtreeMove, SubtreeUndoPayload::Move { .. }) => SubtreeUndoRecoveryKind::Move,
        _ => return Err(err("subtree verb/payload mismatch")),
    };
    let mut m = if let Some(m) = read_pending_subtree_undo_readonly(c)? {
        if m.op_id != e.op_id {
            return Err(err("different subtree undo recovery pending"));
        }
        if m.kind != kind {
            return Err(err("subtree recovery kind mismatch"));
        }
        m
    } else {
        preflight(repo, paths, payload)?;
        family_edit(&mut FamilyStore::new(c).read()?, payload, false)?;
        if dry {
            return Ok(());
        }
        let m = PendingSubtreeUndoMarker {
            op_id: e.op_id.clone(),
            kind,
            in_flight_worktree: None,
            removed_worktrees: BTreeSet::new(),
            completed_worktrees: BTreeSet::new(),
            in_flight_ref: None,
            completed_refs: BTreeSet::new(),
            family_published: false,
            journal_stamped: false,
            dirty_undo_shelves: Default::default(),
            dirty_undo_restored: Default::default(),
        };
        save(c, &m, false)?;
        m
    };
    let stamped = list_entries(c)?
        .iter()
        .find(|row| row.op_id == e.op_id)
        .ok_or_else(|| err("subtree journal entry missing"))?
        .undone_at_ms
        .is_some();
    if m.journal_stamped || stamped {
        m.journal_stamped = true;
        final_state(repo, paths, payload, dry)?;
        if !dry {
            super::subtree_own::cleanup(repo, &mut m)?;
            clear_pending_subtree_undo(c)?;
        }
        return Ok(());
    }
    match payload {
        SubtreeUndoPayload::Copy { copied, .. } => {
            for b in copied.iter().rev() {
                copy_worktree(repo, paths, b, &mut m, dry, fp)?;
            }
            copy_refs(repo, copied, &mut m, dry, fp)?;
        }
        SubtreeUndoPayload::Move { moved_branches, .. } => {
            move_refs(repo, paths, moved_branches, &mut m, dry, fp)?
        }
    }
    let store = FamilyStore::new(c);
    if dry {
        return family_edit(&mut store.read()?, payload, m.family_published);
    }
    if !m.family_published {
        stop(fp, F::BeforeFamilyPublish)?;
        store.change(|d| family_edit(d, payload, false))?;
        m.family_published = true;
        save(c, &m, false)?;
    }
    final_state(repo, paths, payload, false)?;
    stop(fp, F::BeforeJournalStamp)?;
    stamp(c, need(lock)?, e)?;
    stop(fp, F::AfterJournalStampBeforeMarkerPersist)?;
    m.journal_stamped = true;
    save(c, &m, false)?;
    stop(fp, F::AfterMarkerPersistBeforeClear)?;
    super::subtree_own::cleanup(repo, &mut m)?;
    clear_pending_subtree_undo(c)
}

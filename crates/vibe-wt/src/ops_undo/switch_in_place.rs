//! Inverse switch captures current work before restoring historical attachment.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::{family::*, ops_journal::branch_payload::*, ops_switch::in_place_tx::*};
pub(super) fn undo(
    repo: &RepoContext,
    _: &WtEnv,
    _: &Paths,
    e: &JournalEntry,
    lock: Option<&JournalLockGuard>,
    dry: bool,
    _: &mut UndoReport,
) -> WtResult<()> {
    let common = &repo.git_common_dir;
    let store = FamilyStore::new(common);
    let mut m = match read_pending_in_place_readonly(common)? {
        Some(m) if m.kind == PendingInPlaceKind::Undo && m.op_id == e.op_id => m,
        Some(_) => return Err(err("different in-place recovery pending")),
        None => {
            let Some(BranchUndoPayload::SwitchInPlace {
                place_id,
                worktree_path,
                old_branch,
                old_detached_oid,
                before_old_record,
                new_branch,
                new_head_oid,
                branch_created,
                before_new_record,
                shelved_old_shelf_id,
                ..
            }) = &e.branch_payload
            else {
                return Err(err("missing switch inverse"));
            };
            let head = repo.git_checked(worktree_path, &["rev-parse", "HEAD"])?;
            if repo.git_checked(worktree_path, &["symbolic-ref", "-q", "--short", "HEAD"])?
                != *new_branch
            {
                return Err(err("undo checkout attachment changed"));
            }
            if *branch_created
                && (head != *new_head_oid
                    || ops_merge::resolve_ref_commit(repo, &local_branch_ref(new_branch))?
                        .as_deref()
                        != Some(new_head_oid)
                    || !ops_remove::gates::dirty_files_porcelain_z(repo, worktree_path)?.is_empty())
            {
                return Err(err("cannot undo created branch with subsequent changes"));
            }
            let d = overlay_live_inventory(&store)?;
            let place = d
                .places
                .get(place_id)
                .ok_or_else(|| err("undo place missing"))?;
            let to_dest = match old_branch {
                Some(b) => {
                    if repo.list_worktrees()?.iter().any(|w| {
                        !w.is_prunable && w.path != *worktree_path && w.branch.as_deref() == Some(b)
                    }) {
                        return Err(err("undo branch already open in another place"));
                    }
                    PendingCheckoutTarget::Branch {
                        name: b.clone(),
                        target_oid: ops_merge::resolve_ref_commit(repo, &local_branch_ref(b))?
                            .ok_or_else(|| err("undo branch missing"))?,
                        create: false,
                        created_parent_ref: None,
                    }
                }
                None => PendingCheckoutTarget::Detached {
                    oid: old_detached_oid
                        .clone()
                        .ok_or_else(|| err("missing undo target"))?,
                },
            };
            preflight_no_ignored_tree_clobber(repo, worktree_path, &head, to_dest.target_oid())?;
            let rollback_to_branch_record = old_branch
                .as_deref()
                .and_then(|b| d.branches.get(&local_branch_ref(b)))
                .cloned();
            let target_shelf_to_restore = rollback_to_branch_record
                .as_ref()
                .map_or_else(|| shelved_old_shelf_id.clone(), |r| r.shelf_id.clone());
            let m = PendingInPlaceMarker {
                op_id: e.op_id.clone(),
                idempotency_key: format!("in-place:{}", e.op_id),
                kind: PendingInPlaceKind::Undo,
                phase: PendingInPlacePhase::ShelvingSource,
                place_id: place_id.clone(),
                worktree_path: worktree_path.clone(),
                from_dest: PendingCheckoutTarget::Branch {
                    name: new_branch.clone(),
                    target_oid: head,
                    create: false,
                    created_parent_ref: None,
                },
                to_dest,
                rollback_place_attachment: place.attachment.clone(),
                rollback_place_head_cursor: place.head_cursor.clone(),
                rollback_from_branch_record: d.branches.get(&local_branch_ref(new_branch)).cloned(),
                rollback_to_branch_record,
                historical_before_old_record: before_old_record.clone(),
                historical_before_new_record: before_new_record.clone(),
                planned_source_shelf_id: format!("shelf-{}-undo-src", e.op_id),
                source_shelf_outcome: if *branch_created {
                    SourceShelfOutcome::CleanNone
                } else {
                    SourceShelfOutcome::Pending
                },
                target_shelf_to_restore,
                target_shelf_applied: false,
                delete_created_branch_on_undo: branch_created
                    .then(|| (new_branch.clone(), new_head_oid.clone())),
                backup_ref: None,
                rollback_reason: None,
            };
            if !dry {
                write_pending_in_place(common, &m)?;
            }
            m
        }
    };
    if !m.worktree_path.is_dir() {
        return Err(err("undo place missing"));
    }
    if dry {
        use PendingInPlacePhase::*;
        let target = match m.phase {
            ShelvingSource | SwitchingCheckout => Some(m.to_dest.target_oid()),
            CompensatingCheckout => Some(m.from_dest.target_oid()),
            _ => None,
        };
        if let Some(target) = target {
            let head = repo.git_checked(&m.worktree_path, &["rev-parse", "HEAD"])?;
            preflight_no_ignored_tree_clobber(repo, &m.worktree_path, &head, target)?;
        }
        return Ok(());
    }
    drive_pending_in_place_state_machine(
        repo,
        &store,
        &ShelfStore::new(common),
        lock.ok_or_else(|| err("missing journal lock"))?,
        &mut m,
    )
    .map(|_| ())
}

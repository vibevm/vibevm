//! Checked checkout and durable forward, inverse and compensating phases.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::ops_merge::resolve_ref_commit;
use crate::ops_remove::branch_delete::delete_proven;
use crate::{family::*, ops_journal::branch_payload::*, ops_journal::*};
use std::collections::BTreeMap;
pub(crate) enum CheckedSwitchDest<'a> {
    ExistingBranch {
        branch: &'a str,
        expected_oid: &'a str,
    },
    CreateBranch {
        branch: &'a str,
        start_oid: &'a str,
    },
    Detach {
        oid: &'a str,
    },
}
impl CheckedSwitchDest<'_> {
    fn oid(&self) -> &str {
        match self {
            Self::ExistingBranch { expected_oid, .. } => expected_oid,
            Self::CreateBranch { start_oid, .. } => start_oid,
            Self::Detach { oid } => oid,
        }
    }
}
fn entries(r: &RepoContext, oid: &str) -> WtResult<BTreeMap<String, String>> {
    let out = r.git(&r.git_common_dir, &["ls-tree", "-r", "-t", "-z", oid])?;
    if !out.success {
        return Err(gate(
            &r.git_common_dir,
            "checkout-tree",
            "cannot inspect destination tree",
        ));
    }
    std::str::from_utf8(&out.stdout)
        .map_err(|_| gate(&r.git_common_dir, "checkout-tree", "non-UTF8 tree path"))?
        .split_terminator('\0')
        .map(|s| {
            let (header, p) = s
                .split_once('\t')
                .ok_or_else(|| gate(&r.git_common_dir, "checkout-tree", "malformed tree"))?;
            Ok((p.into(), header.into()))
        })
        .collect()
}
pub(crate) fn preflight_no_ignored_tree_clobber(
    r: &RepoContext,
    root: &Path,
    old: &str,
    dest: &str,
) -> WtResult<()> {
    let a = entries(r, old)?;
    let b = entries(r, dest)?;
    r.git_checked(
        root,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=all",
            "--ignored=matching",
        ],
    )?;
    for (p, entry) in &b {
        if a.get(p) == Some(entry) {
            continue;
        }
        let mut ancestor = PathBuf::new();
        for component in Path::new(p).components() {
            if !matches!(component, std::path::Component::Normal(_)) {
                return Err(gate(root, "ignored-checkout-collision", "unsafe tree path"));
            }
            ancestor.push(component);
            let disk = root.join(&ancestor);
            let m = match fs::symlink_metadata(&disk) {
                Ok(m) => m,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
                Err(e) => return Err(WtError::io(&disk, e)),
            };
            let rel = ancestor
                .to_str()
                .ok_or_else(|| gate(root, "ignored-checkout-collision", "non-UTF8 path"))?;
            let ignored = r.git(
                root,
                &[
                    "--no-optional-locks",
                    "check-ignore",
                    "--quiet",
                    "--no-index",
                    "--",
                    rel,
                ],
            )?;
            if !matches!(ignored.status_code, Some(0 | 1)) {
                return Err(gate(
                    root,
                    "ignored-checkout-collision",
                    "cannot inspect ignored path",
                ));
            }
            if ignored.success
                || (rel != p && (!m.is_dir() || m.is_symlink()) && a.get(rel) != b.get(rel))
            {
                return Err(gate(
                    root,
                    "ignored-checkout-collision",
                    format!(
                        "destination branch tracks `{p}` which collides with place-owned ignored path `{rel}`"
                    ),
                ));
            }
        }
    }
    crate::ops_advance::obstruction::check_target_worktree_obstructions(r, root, old, dest)
}
pub(crate) fn checked_switch_checkout(
    r: &RepoContext,
    root: &Path,
    dest: CheckedSwitchDest<'_>,
) -> WtResult<String> {
    let live = r.git_checked(
        root,
        &["--no-optional-locks", "rev-parse", "--verify", "HEAD"],
    )?;
    preflight_no_ignored_tree_clobber(r, root, &live, dest.oid())?;
    crate::ops_advance::obstruction::check_target_worktree_obstructions(
        r,
        root,
        &live,
        dest.oid(),
    )?;
    crate::local_history::hooks::before_worktree_mutation(
        &r.git_common_dir,
        root,
        &crate::WtEnv::from_process(),
        None,
        crate::local_history::HistoryReason::SwitchInPlace,
        Some("switch in-place"),
    );
    match &dest {
        CheckedSwitchDest::ExistingBranch {
            branch,
            expected_oid,
        } => {
            if resolve_ref_commit(r, &local_branch_ref(branch))?.as_deref() != Some(expected_oid) {
                return Err(gate(
                    root,
                    "checkout-target-changed",
                    "destination ref moved",
                ));
            }
            r.git_checked(
                root,
                &["switch", "-q", "--no-overwrite-ignore", "--", branch],
            )?;
        }
        CheckedSwitchDest::CreateBranch { branch, start_oid } => {
            r.git_checked(
                root,
                &[
                    "switch",
                    "-q",
                    "--no-overwrite-ignore",
                    "-c",
                    branch,
                    "--",
                    start_oid,
                ],
            )?;
        }
        CheckedSwitchDest::Detach { oid } => {
            r.git_checked(
                root,
                &[
                    "switch",
                    "-q",
                    "--no-overwrite-ignore",
                    "--detach",
                    "--",
                    oid,
                ],
            )?;
        }
    }
    let oid = r.git_checked(root, &["rev-parse", "--verify", "HEAD"])?;
    if oid != dest.oid() {
        return Err(gate(
            root,
            "checkout-target-changed",
            "post-switch HEAD differs from pinned commit",
        ));
    }
    Ok(oid)
}
fn matches(r: &RepoContext, path: &Path, dest: &PendingCheckoutTarget) -> WtResult<bool> {
    let attached = r.git(path, &["symbolic-ref", "-q", "HEAD"])?;
    let attachment = dest.branch_name().map(local_branch_ref);
    Ok(if attached.success {
        attachment.as_deref() == Some(attached.stdout_trimmed().as_str())
    } else {
        attached.status_code == Some(1) && attachment.is_none()
    } && r.git_checked(path, &["rev-parse", "HEAD"])? == dest.target_oid())
}
fn switch(r: &RepoContext, path: &Path, dest: &PendingCheckoutTarget) -> WtResult<()> {
    if matches(r, path, dest)? {
        return Ok(());
    }
    let checked = match dest {
        PendingCheckoutTarget::Detached { oid } => CheckedSwitchDest::Detach { oid },
        PendingCheckoutTarget::Branch {
            name,
            target_oid,
            create,
            ..
        } => {
            if *create && resolve_ref_commit(r, &local_branch_ref(name))?.is_none() {
                CheckedSwitchDest::CreateBranch {
                    branch: name,
                    start_oid: target_oid,
                }
            } else {
                CheckedSwitchDest::ExistingBranch {
                    branch: name,
                    expected_oid: target_oid,
                }
            }
        }
    };
    checked_switch_checkout(r, path, checked).map(|_| ())
}
fn phase(c: &Path, m: &mut PendingInPlaceMarker, p: PendingInPlacePhase) -> WtResult<()> {
    m.phase = p;
    write_pending_in_place(c, m)
}
fn publish_forward(
    s: &FamilyStore,
    m: &PendingInPlaceMarker,
    retained: Option<String>,
) -> WtResult<()> {
    if let PendingCheckoutTarget::Branch {
        name,
        target_oid,
        create,
        created_parent_ref,
    } = &m.to_dest
    {
        record_in_place_switch(
            s,
            &m.worktree_path,
            name,
            target_oid,
            m.from_dest.branch_name(),
            m.captured_source_shelf_id(),
            retained,
            created_parent_ref.as_deref(),
            create.then_some(target_oid.as_str()),
        )?;
    }
    Ok(())
}
fn cursor(dest: &PendingCheckoutTarget) -> (PlaceAttachment, Option<HeadCursor>) {
    (
        match dest {
            PendingCheckoutTarget::Branch { name, .. } => PlaceAttachment::Attached {
                branch: name.clone(),
            },
            PendingCheckoutTarget::Detached { oid } => PlaceAttachment::Detached {
                oid: Some(oid.clone()),
            },
        },
        Some(HeadCursor {
            head_oid: Some(dest.target_oid().into()),
            attached_branch: dest.branch_name().map(str::to_owned),
            reflog_tip_entry: None,
        }),
    )
}
fn publish_undo(r: &RepoContext, s: &FamilyStore, m: &PendingInPlaceMarker) -> WtResult<()> {
    let d = s.read()?;
    let mut records = vec![];
    let mut remove = vec![];
    if let Some(name) = m.from_dest.branch_name() {
        let key = local_branch_ref(name);
        if m.delete_created_branch_on_undo.is_some() {
            remove.push(key);
        } else if let Some(mut b) = m
            .historical_before_new_record
            .clone()
            .or_else(|| d.branches.get(&key).cloned())
        {
            b.shelf_id = m.captured_source_shelf_id();
            b.last_tip = resolve_ref_commit(r, &key)?;
            b.home = match &b.home {
                BranchHome::Deferred { place_id } if d.places.contains_key(place_id) => {
                    b.home.clone()
                }
                _ => BranchHome::Shelved,
            };
            records.push(b);
        }
    }
    if let Some(name) = m.to_dest.branch_name() {
        let key = local_branch_ref(name);
        let mut b = m
            .historical_before_old_record
            .clone()
            .or_else(|| d.branches.get(&key).cloned())
            .ok_or_else(|| gate(&m.worktree_path, "undo-state", "missing old branch record"))?;
        b.home = BranchHome::Active {
            place_id: m.place_id.clone(),
        };
        b.shelf_id = None;
        b.last_tip = Some(m.to_dest.target_oid().into());
        records.push(b);
    }
    let (a, c) = cursor(&m.to_dest);
    restore_branch_undo_state(s, &records, &remove, &[], None, Some((&m.place_id, a, c)))
}
fn forward_entry(m: &PendingInPlaceMarker) -> WtResult<JournalEntry> {
    let name = m.to_dest.branch_name().ok_or_else(|| {
        gate(
            &m.worktree_path,
            "forward-state",
            "missing destination branch",
        )
    })?;
    let mut e = JournalEntry::new(
        JournalVerb::SwitchInPlace,
        true,
        format!("switched place {} to {name}", m.place_id),
    );
    e.op_id = m.op_id.clone();
    e.idempotency_key = Some(m.idempotency_key.clone());
    e.branch_payload = Some(BranchUndoPayload::SwitchInPlace {
        place_id: m.place_id.clone(),
        worktree_path: m.worktree_path.clone(),
        old_branch: m.from_dest.branch_name().map(str::to_owned),
        old_detached_oid: m
            .from_dest
            .branch_name()
            .is_none()
            .then(|| m.from_dest.target_oid().into()),
        before_old_record: m.historical_before_old_record.clone(),
        new_branch: name.into(),
        new_head_oid: m.to_dest.target_oid().into(),
        branch_created: m.to_dest.created_branch_full_ref().is_some(),
        before_new_record: m.historical_before_new_record.clone(),
        shelved_old_shelf_id: m.captured_source_shelf_id(),
        restored_target_shelf_id: m.target_shelf_to_restore.clone(),
    });
    Ok(e)
}
pub(crate) fn drive_pending_in_place_state_machine(
    r: &RepoContext,
    s: &FamilyStore,
    shelves: &crate::ShelfStore,
    lock: &JournalLockGuard,
    m: &mut PendingInPlaceMarker,
) -> WtResult<usize> {
    use PendingInPlacePhase::*;
    let c = &r.git_common_dir;
    crate::local_history::hooks::before_worktree_mutation(
        c,
        &m.worktree_path,
        &crate::WtEnv::from_process(),
        Some(&m.op_id),
        crate::local_history::HistoryReason::SwitchInPlace,
        Some("switch in-place"),
    );
    let mut restored = 0;
    loop {
        match m.phase {
            ShelvingSource => {
                if m.source_shelf_outcome == SourceShelfOutcome::Pending {
                    m.source_shelf_outcome = match m.from_dest.branch_name() {
                        Some(b) => shelves
                            .shelve_worktree_with_id(
                                r,
                                &m.worktree_path,
                                b,
                                Some(&m.place_id),
                                true,
                                &m.planned_source_shelf_id,
                                crate::ShelfCaptureHooks::default(),
                            )?
                            .map_or(SourceShelfOutcome::CleanNone, |s| {
                                SourceShelfOutcome::Captured(s.shelf_id)
                            }),
                        None => SourceShelfOutcome::CleanNone,
                    };
                }
                phase(c, m, SwitchingCheckout)?;
            }
            SwitchingCheckout => {
                let result = (|| {
                    if let (Some(b), Some(sid)) =
                        (m.from_dest.branch_name(), m.captured_source_shelf_id())
                    {
                        set_branch_shelf_id(s, b, Some(sid))?;
                    }
                    switch(r, &m.worktree_path, &m.to_dest)
                })();
                if let Err(e) = result {
                    m.rollback_reason = Some(e.to_string());
                    phase(c, m, CompensatingCheckout)?;
                } else {
                    phase(c, m, UnshelvingTarget)?;
                }
            }
            UnshelvingTarget => {
                if !m.target_shelf_applied
                    && let Some(sid) = &m.target_shelf_to_restore
                {
                    match shelves.unshelve_idempotent_for_recovery(
                        r,
                        &m.worktree_path,
                        sid,
                        m.to_dest.target_oid(),
                    ) {
                        Ok(crate::ShelfRestoreOutcome::Applied { restored_paths }) => {
                            crate::git_client::changelists::restore_from_shelf_if_present(
                                c,
                                shelves,
                                sid,
                                &m.place_id,
                            )?;
                            restored = restored_paths
                        }
                        Ok(crate::ShelfRestoreOutcome::Conflicted { conflicts }) => {
                            m.rollback_reason = Some(format!("shelf conflicts: {conflicts:?}"));
                            phase(c, m, CompensatingCheckout)?;
                            continue;
                        }
                        Err(e) => {
                            let _ = publish_forward(s, m, Some(sid.clone()));
                            return Err(e);
                        }
                    }
                }
                m.target_shelf_applied = true;
                phase(
                    c,
                    m,
                    if m.kind == PendingInPlaceKind::Undo {
                        DeletingCreatedBranch
                    } else {
                        PublishingMetadata
                    },
                )?;
            }
            DeletingCreatedBranch => {
                if let Some((b, oid)) = &m.delete_created_branch_on_undo
                    && resolve_ref_commit(r, &local_branch_ref(b))?.is_some()
                {
                    if m.backup_ref.is_none() {
                        m.backup_ref =
                            Some(backup_refs::create_unified_backup_ref_at_common(c, b, oid)?);
                        write_pending_in_place(c, m)?;
                    }
                    delete_proven(r, b, oid)?;
                }
                phase(c, m, PublishingMetadata)?;
            }
            PublishingMetadata => {
                if m.kind == PendingInPlaceKind::Forward {
                    publish_forward(s, m, None)?;
                    append_entry_locked(c, lock, &forward_entry(m)?)?;
                } else {
                    publish_undo(r, s, m)?;
                    mark_entry_undone_locked(
                        c,
                        lock,
                        &m.op_id,
                        chrono::Utc::now().timestamp_millis() as u64,
                    )?;
                }
                if let Some(sid) = &m.target_shelf_to_restore {
                    let _ = shelves.drop_shelf(r, sid);
                }
                clear_pending_in_place(c)?;
                return Ok(restored);
            }
            CompensatingCheckout => {
                if let Err(e) = switch(r, &m.worktree_path, &m.from_dest) {
                    let _ = publish_forward(s, m, m.target_shelf_to_restore.clone());
                    return Err(gate(
                        &m.worktree_path,
                        "rollback-checkout-obstructed",
                        format!(
                            "rollback checkout obstructed ({e}); both shelves and refs are preserved; remove the obstruction and re-run `{}`",
                            m.recovery_command()
                        ),
                    ));
                }
                if m.kind == PendingInPlaceKind::Forward
                    && let Some(key) = m.to_dest.created_branch_full_ref()
                    && resolve_ref_commit(r, &key)?.as_deref() == Some(m.to_dest.target_oid())
                {
                    delete_proven(r, display_branch_name(&key), m.to_dest.target_oid())?;
                }
                phase(c, m, CompensatingRestoreSource)?;
            }
            CompensatingRestoreSource => {
                if let Some(sid) = m.captured_source_shelf_id()
                    && !matches!(
                        shelves.unshelve_idempotent_for_recovery(
                            r,
                            &m.worktree_path,
                            &sid,
                            m.from_dest.target_oid()
                        ),
                        Ok(crate::ShelfRestoreOutcome::Applied { .. })
                    )
                {
                    if let Some(b) = m.from_dest.branch_name() {
                        let _ = record_in_place_switch(
                            s,
                            &m.worktree_path,
                            b,
                            m.from_dest.target_oid(),
                            m.to_dest.branch_name(),
                            m.target_shelf_to_restore.clone(),
                            Some(sid.clone()),
                            None,
                            None,
                        );
                    }
                    return Err(gate(
                        &m.worktree_path,
                        "rollback-shelf-restore-blocked",
                        format!(
                            "source shelf `{sid}` could not be restored during rollback; resolve the working-tree obstruction and retry"
                        ),
                    ));
                }
                if let Some(sid) = m.captured_source_shelf_id() {
                    crate::git_client::changelists::restore_from_shelf_if_present(
                        c,
                        shelves,
                        &sid,
                        &m.place_id,
                    )?;
                }
                phase(c, m, CompensatingPublishRollback)?;
            }
            CompensatingPublishRollback => {
                let remove = (m.kind == PendingInPlaceKind::Forward)
                    .then(|| m.to_dest.created_branch_full_ref())
                    .flatten();
                restore_in_place_rollback_family_state(
                    s,
                    &m.place_id,
                    m.rollback_place_attachment.clone(),
                    m.rollback_place_head_cursor.clone(),
                    m.rollback_from_branch_record.as_ref(),
                    m.rollback_to_branch_record.as_ref(),
                    m.target_shelf_to_restore.as_deref(),
                    remove.as_deref(),
                )?;
                if let Some(sid) = m.captured_source_shelf_id() {
                    let _ = shelves.drop_shelf(r, &sid);
                }
                clear_pending_in_place(c)?;
                return Err(gate(
                    &m.worktree_path,
                    if m.kind == PendingInPlaceKind::Forward {
                        "in-place-shelf-conflict"
                    } else {
                        "undo-shelf-conflict"
                    },
                    m.rollback_reason
                        .clone()
                        .unwrap_or_else(|| "rolled back in-place switch".into()),
                ));
            }
        }
    }
}

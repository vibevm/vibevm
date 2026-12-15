specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::{
    accumulate::{git, precondition as err},
    symlink::*,
    *,
};
use crate::{
    RepoContext, WtEnv, WtError, WtResult,
    family::*,
    ops_journal::writers::*,
    ops_journal::*,
    ops_merge::{is_ancestor, resolve_ref_commit},
    slots::SlotAllocator,
};
use SubtreeOpFailpoint as F;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

pub(super) fn stop(fp: F, at: F) -> WtResult<()> {
    if fp == at {
        Err(err(format!("injected {fp:?}")))
    } else {
        Ok(())
    }
}
pub(super) fn pending(repo: &RepoContext) -> WtResult<()> {
    if read_pending_subtree_own_gc_guard_readonly(&repo.git_common_dir)
        .map_err(|e| err(format!("{e}; run --continue or --abort")))?
        .is_some()
    {
        return Err(err("pending own replay; run --continue or --abort"));
    }
    if read_pending_subtree_op_readonly(&repo.git_common_dir)?.is_some() {
        return Err(err(
            "pending subtree forward recovery; recover before another operation",
        ));
    }
    Ok(())
}
pub(super) fn compute_rewritten_frontiers(
    repo: &RepoContext,
    s: &SubtreeSelection,
    plan: &AccumulatePlan,
) -> WtResult<BTreeMap<String, Vec<String>>> {
    let mut remap = plan.rewritten_commits.clone();
    for e in &plan.entries {
        remap.insert(e.original_entry_oid.clone(), e.accumulated_oid.clone());
    }
    let mut result = BTreeMap::new();
    for b in &s.branches {
        let tip = plan
            .rewritten_tips
            .iter()
            .find(|t| t.full_ref == b.full_ref)
            .ok_or_else(|| err("missing rewritten tip"))?;
        let chain = git(repo, &["rev-list", "--first-parent", &tip.new_tip_oid])?;
        let internal = b
            .logical_parent
            .as_ref()
            .is_some_and(|p| s.branches.iter().any(|b| &b.full_ref == p));
        let mut frontier = if internal {
            b.fork_frontier
                .iter()
                .map(|f| remap.get(f).unwrap_or(f).clone())
                .collect::<Vec<_>>()
        } else {
            let entry = chain
                .lines()
                .find_map(|oid| plan.entries.iter().find(|e| e.accumulated_oid == oid));
            entry
                .map(|e| {
                    if e.reused_identity {
                        vec![e.accumulated_oid.clone()]
                    } else {
                        e.parent_oids.clone()
                    }
                })
                .unwrap_or_default()
        };
        if !internal
            && plan
                .entries
                .iter()
                .any(|e| e.reused_identity && e.original_entry_oid == b.tip_oid)
            && is_ancestor(repo, &b.tip_oid, &plan.destination_oid)?
        {
            frontier = vec![tip.new_tip_oid.clone()];
        }
        frontier.sort();
        frontier.dedup();
        if frontier.is_empty() || !chain.lines().any(|c| frontier.iter().any(|f| c == f)) {
            return Err(err("rewritten frontier missing from first-parent lineage"));
        }
        for f in &frontier {
            if !is_valid_hex_oid(f)
                || resolve_ref_commit(repo, f)?.is_none()
                || !is_ancestor(repo, f, &tip.new_tip_oid)?
            {
                return Err(err("invalid rewritten frontier"));
            }
        }
        result.insert(b.full_ref.clone(), frontier);
    }
    Ok(result)
}
pub(super) fn semantic(a: &FamilyDocument, b: &FamilyDocument) -> bool {
    a.places == b.places && a.branches == b.branches
}
pub(super) fn publish(
    repo: &RepoContext,
    m: &mut PendingSubtreeOpMarker,
    mut after: FamilyDocument,
    fp: F,
) -> WtResult<()> {
    after.sync_legacy_nodes();
    after.validate()?;
    m.expected_after_family = Some(after.clone());
    write_pending_subtree_op(&repo.git_common_dir, m)?;
    stop(fp, F::BeforeFamilyPublish)?;
    FamilyStore::new(&repo.git_common_dir).change(|d| {
        if !m.before_family.as_ref().is_some_and(|b| semantic(d, b)) {
            return Err(err("family changed during planning"));
        }
        d.places = after.places.clone();
        d.branches = after.branches.clone();
        d.next_id = d.next_id.max(after.next_id);
        d.sync_legacy_nodes();
        d.validate()
    })?;
    stop(fp, F::CrashAfterFamilyPublishBeforeMarkerPersist)
}
pub(super) fn marker(
    before: FamilyDocument,
    kind: SubtreeUndoRecoveryKind,
) -> PendingSubtreeOpMarker {
    let op_id = next_op_id();
    PendingSubtreeOpMarker {
        idempotency_key: format!("subtree:{op_id}"),
        op_id,
        kind,
        backup_refs: vec![],
        before_family: Some(before),
        expected_after_family: None,
        family_rollback_done: false,
        refs: vec![],
        worktrees: vec![],
        symlinks: vec![],
        unresolved_reason: None,
    }
}
pub(super) fn parent_roots(d: &FamilyDocument, s: &SubtreeSelection) -> Vec<PathBuf> {
    d.places
        .values()
        .filter(|p| {
            p.attachment
                .attached_branch()
                .is_some_and(|b| s.cut_off_ancestor_refs.contains(&local_branch_ref(b)))
        })
        .map(|p| PathBuf::from(&p.path))
        .collect()
}
pub(super) fn active(repo: &RepoContext) -> WtResult<BTreeMap<String, PathBuf>> {
    Ok(repo
        .list_worktrees()?
        .into_iter()
        .filter(|w| !w.is_prunable)
        .filter_map(|w| w.branch.map(|b| (b, w.path)))
        .collect())
}
pub(super) fn recheck(
    repo: &RepoContext,
    s: &SubtreeSelection,
    dst: &str,
    oid: &str,
    checkouts: &BTreeMap<String, PathBuf>,
) -> WtResult<()> {
    if accumulate::live(repo, dst)? != oid || &active(repo)? != checkouts {
        return Err(err(
            "destination or checkout inventory changed during preflight",
        ));
    }
    for b in &s.branches {
        if accumulate::live(repo, &b.full_ref)? != b.tip_oid {
            return Err(err("source tip changed during preflight"));
        }
    }
    Ok(())
}
pub(super) fn ensure_destination(d: &mut FamilyDocument, dst: &str, oid: &str) {
    d.branches
        .entry(dst.into())
        .or_insert_with(|| BranchRecord {
            full_ref: dst.into(),
            name: display_branch_name(dst).into(),
            last_tip: Some(oid.into()),
            logical_parent: None,
            merge_target: None,
            fork_frontier: vec![oid.into()],
            fork_confidence: ForkConfidence::Inferred,
            home: BranchHome::Shelved,
            shelf_id: None,
            remote_cache: None,
            updated_at_ms: 0,
        });
}
pub(super) fn destination_place(d: &FamilyDocument, dst: &str) -> Option<String> {
    match &d.branches.get(dst)?.home {
        BranchHome::Active { place_id } | BranchHome::Deferred { place_id } => {
            Some(place_id.clone())
        }
        _ => None,
    }
}
pub(super) fn admin(repo: &RepoContext, p: &Path) -> WtResult<PathBuf> {
    let raw = repo.git_checked(p, &["rev-parse", "--absolute-git-dir"])?;
    Ok(PathBuf::from(raw))
}
pub(super) fn add_place(
    repo: &RepoContext,
    d: &mut FamilyDocument,
    path: &Path,
    branch: &str,
    oid: &str,
    parent: Option<String>,
) -> WtResult<String> {
    let n = d.next_id;
    d.next_id = n
        .checked_add(1)
        .ok_or_else(|| err("family ID space exhausted"))?;
    let id = format!("wt{n}");
    let admin = admin(repo, path)?;
    let name = admin
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| err("invalid worktree admin name"))?;
    let slot = d
        .places
        .values()
        .map(|p| p.rainbow_slot)
        .max()
        .unwrap_or(0)
        .checked_add(1)
        .ok_or_else(|| err("slot exhausted"))?;
    d.places.insert(
        id.clone(),
        PlaceRecord {
            id: id.clone(),
            reg_generation: 1,
            git_id: format!("worktrees/{name}"),
            path: fs::canonicalize(path)
                .map_err(|e| WtError::io(path, e))?
                .to_string_lossy()
                .into(),
            label: branch.into(),
            parent_place: parent,
            created_from_oid: Some(oid.into()),
            transfer_mode: TransferMode::CommitsOnly,
            rainbow_slot: slot,
            reparented_from: None,
            attachment: PlaceAttachment::Attached {
                branch: branch.into(),
            },
            head_cursor: Some(HeadCursor {
                head_oid: Some(oid.into()),
                attached_branch: Some(branch.into()),
                reflog_tip_entry: None,
            }),
            created_at_ms: 0,
        },
    );
    Ok(id)
}
fn registered(repo: &RepoContext, p: &Path) -> WtResult<Option<String>> {
    let canon = crate::git::canonicalize_with_parents;
    Ok(repo
        .list_worktrees()?
        .into_iter()
        .find(|w| canon(&w.path) == canon(p))
        .map(|w| w.branch.unwrap_or_default()))
}
fn slot_release(repo: &RepoContext, w: &PendingSubtreeWorktreeRecord) -> WtResult<()> {
    let alloc = SlotAllocator::new(&repo.git_common_dir, &repo.repo_name, 100);
    for r in alloc.list()? {
        if (Some(r.slot) == w.slot && r.path != w.path)
            || (r.path == w.path && (Some(r.slot) != w.slot || r.branch != w.branch))
            || (w.rollback_done && (r.path == w.path || Some(r.slot) == w.slot))
        {
            return Err(err("copy slot ownership changed"));
        }
    }
    alloc.release(&w.path)?;
    Ok(())
}
fn rollback_inner(repo: &RepoContext, m: &mut PendingSubtreeOpMarker, fp: F) -> WtResult<()> {
    let c = &repo.git_common_dir;
    stop(fp, F::FailBeforeJournalAndFailRollbackOnce)?;
    if let Some(before) = &m.before_family {
        FamilyStore::new(c).change(|d| {
            if semantic(d, before) {
                return Ok(());
            }
            if !m
                .expected_after_family
                .as_ref()
                .is_some_and(|a| semantic(d, a))
            {
                return Err(err("family drift; refusing recovery overwrite"));
            }
            d.places = before.places.clone();
            d.branches = before.branches.clone();
            d.next_id = d.next_id.max(before.next_id);
            d.sync_legacy_nodes();
            d.validate()
        })?;
    }
    m.family_rollback_done = true;
    write_pending_subtree_op(c, m)?;
    stop(fp, F::FailRollbackAfterFamilyRestore)?;
    let copy = m.kind == SubtreeUndoRecoveryKind::Copy;
    if copy {
        for i in (0..m.worktrees.len()).rev() {
            let w = m.worktrees[i].clone();
            ancestors(
                w.path
                    .parent()
                    .ok_or_else(|| err("missing worktree parent"))?,
            )?;
            let meta = metadata(&w.path)?;
            let reg = registered(repo, &w.path)?;
            if w.worktree_removed || w.rollback_done {
                if meta.is_some() || reg.is_some() {
                    return Err(err("completed worktree removal replaced"));
                }
            } else if meta.is_some() || reg.is_some() {
                if !meta.is_some_and(|m| m.is_dir() && !vibe_reflink::is_symlink_or_junction(&m))
                    || reg.as_deref() != Some(&w.branch)
                {
                    return Err(err("copied worktree ownership changed"));
                }
                let token = admin(repo, &w.path)?.join("vwt-subtree-owner.token");
                if fs::read_to_string(&token).map_err(|e| WtError::io(&token, e))? != w.owner_token
                    || w.dir_id
                        .is_some_and(|id| vibe_reflink::dir_identity(&w.path).ok() != Some(id))
                {
                    return Err(err("copied worktree token or identity changed"));
                }
                repo.git_checked(
                    c,
                    &["worktree", "remove", "--force", &w.path.to_string_lossy()],
                )?;
                stop(fp, F::FailCopyRollbackAfterWorktreeRemove)?;
            }
            m.worktrees[i].worktree_removed = true;
            write_pending_subtree_op(c, m)?;
            slot_release(repo, &w)?;
            m.worktrees[i].rollback_done = true;
            write_pending_subtree_op(c, m)?;
        }
    } else {
        for i in (0..m.symlinks.len()).rev() {
            rollback_materialized_symlink_record(&m.symlinks[i])?;
            m.symlinks[i].rollback_done = true;
            write_pending_subtree_op(c, m)?;
        }
    }
    for i in (0..m.refs.len()).rev() {
        let r = &m.refs[i];
        let name = local_branch_ref(&r.branch);
        let current = resolve_ref_commit(repo, &name)?;
        if copy
            && repo
                .list_worktrees()?
                .iter()
                .any(|w| w.branch.as_deref() == Some(&r.branch))
        {
            return Err(err("copied ref acquired an unrelated checkout"));
        }
        if current != r.before_oid {
            if current.as_deref() != Some(&r.after_oid) {
                return Err(err("ref drift during subtree recovery"));
            }
            match &r.before_oid {
                Some(before) => {
                    git(repo, &["update-ref", &name, before, &r.after_oid])?;
                }
                None => {
                    git(repo, &["update-ref", "-d", &name, &r.after_oid])?;
                }
            }
        }
        m.refs[i].rollback_done = true;
        write_pending_subtree_op(c, m)?;
        stop(fp, F::FailRollbackAfterFirstRefRestore)?;
    }
    if copy {
        for i in 0..m.symlinks.len() {
            let s = &m.symlinks[i];
            if !m.worktrees.iter().any(|w| w.path == s.wt_root)
                || metadata(&s.wt_root)?.is_some()
                || registered(repo, &s.wt_root)?.is_some()
            {
                return Err(err("copied symlink root still present"));
            }
            m.symlinks[i].rollback_done = true;
            write_pending_subtree_op(c, m)?;
        }
    }
    // Revalidate all final postconditions before removing the only durable intent.
    if let Some(before) = &m.before_family {
        if !semantic(&FamilyStore::new(c).read()?, before) {
            return Err(err("family changed after rollback"));
        }
    }
    for r in &m.refs {
        if resolve_ref_commit(repo, &local_branch_ref(&r.branch))? != r.before_oid {
            return Err(err("ref changed after rollback"));
        }
    }
    for w in &m.worktrees {
        ancestors(
            w.path
                .parent()
                .ok_or_else(|| err("incomplete subtree operation state"))?,
        )?;
        if metadata(&w.path)?.is_some() || registered(repo, &w.path)?.is_some() {
            return Err(err("removed checkout reappeared"));
        }
        slot_release(repo, w)?;
    }
    if !copy {
        for s in &m.symlinks {
            rollback_materialized_symlink_record(s)?;
        }
    }
    clear_pending_subtree_op_for(c, &m.op_id)
}
pub(super) fn rollback_from_marker(
    repo: &RepoContext,
    m: &mut PendingSubtreeOpMarker,
    fp: F,
) -> WtResult<()> {
    if let Err(e) = rollback_inner(repo, m, fp) {
        m.unresolved_reason = Some(e.to_string());
        write_pending_subtree_op(&repo.git_common_dir, m)?;
        return Err(e);
    }
    Ok(())
}
/// Reconcile a durable publication or resume ownership-checked rollback.
/// ```
/// let _ = vibe_wt::ops_subtree::recover_pending_subtree_op;
/// ```
pub fn recover_pending_subtree_op(cwd: &Path, _env: &WtEnv) -> WtResult<Option<String>> {
    let repo = RepoContext::discover(cwd)?;
    let c = &repo.git_common_dir;
    let _lease = crate::ops_promote::journal::lease(c)?;
    let Some(mut m) = read_pending_subtree_op_readonly(c)? else {
        return Ok(None);
    };
    match probe_subtree_journal_durable(c, &m.idempotency_key) {
        JournalDurableState::Durable(id) => {
            clear_pending_subtree_op_for(c, &m.op_id)?;
            Ok(Some(id))
        }
        JournalDurableState::Unknown(why) => {
            m.unresolved_reason = Some(why.clone());
            write_pending_subtree_op(c, &m)?;
            Err(err(why))
        }
        JournalDurableState::NotPublished => {
            rollback_from_marker(&repo, &mut m, F::None)?;
            Ok(Some(m.op_id))
        }
    }
}
pub(super) fn finish(
    repo: &RepoContext,
    m: &mut PendingSubtreeOpMarker,
    result: WtResult<String>,
    fp: F,
) -> WtResult<String> {
    let c = &repo.git_common_dir;
    match result {
        Ok(id) => {
            clear_pending_subtree_op_for(c, &m.op_id)?;
            Ok(id)
        }
        Err(e) => {
            if matches!(
                fp,
                F::CrashAfterMoveRefCasBeforeMarkerPersist
                    | F::CrashAfterFamilyPublishBeforeMarkerPersist
                    | F::CrashAfterSymlinkUnlinkBeforeRenameLeaveOnDisk
            ) {
                return Err(e);
            }
            match probe_subtree_journal_durable(c, &m.idempotency_key) {
                JournalDurableState::Durable(id) => {
                    clear_pending_subtree_op_for(c, &m.op_id)?;
                    Ok(id)
                }
                JournalDurableState::Unknown(why) => {
                    m.unresolved_reason = Some(why.clone());
                    write_pending_subtree_op(c, m)?;
                    Err(err(format!("{e}; journal outcome unknown: {why}")))
                }
                JournalDurableState::NotPublished => match rollback_from_marker(repo, m, fp) {
                    Ok(()) => Err(e),
                    Err(inverse) => Err(err(format!("{e}; rollback incomplete: {inverse}"))),
                },
            }
        }
    }
}
pub(super) fn journal(
    repo: &RepoContext,
    m: &PendingSubtreeOpMarker,
    payload: SubtreeUndoPayload,
    root_name: &str,
    fp: F,
) -> WtResult<String> {
    if matches!(
        fp,
        F::BeforeJournalRecord
            | F::FailBeforeJournalAndFailRollbackOnce
            | F::FailRollbackAfterFamilyRestore
            | F::FailRollbackAfterFirstRefRestore
            | F::FailCopyRollbackAfterWorktreeRemove
    ) {
        return Err(err(format!("injected {fp:?}")));
    }
    let (verb, dst, strategy) = match &payload {
        SubtreeUndoPayload::Copy {
            target_branch,
            strategy,
            ..
        } => ("copied", target_branch, strategy),
        SubtreeUndoPayload::Move {
            target_branch,
            strategy,
            ..
        } => ("moved", target_branch, strategy),
    };
    let strategy = match strategy.as_str() {
        "AsIs" => "as-is",
        "Accumulate" => "accumulate",
        "Own" => "own",
        s => s,
    };
    let summary = format!("{verb} {root_name} onto {dst} ({strategy})");
    record_subtree_journal_idempotent(
        &repo.git_common_dir,
        if m.kind == SubtreeUndoRecoveryKind::Copy {
            JournalVerb::SubtreeCopy
        } else {
            JournalVerb::SubtreeMove
        },
        m.idempotency_key.clone(),
        summary,
        payload,
        m.backup_refs.clone(),
        None,
        || {
            if fp == F::AfterJournalAppendRunZeroGcThenReturnErr {
                gc_expired_history(repo, 0, false)?;
                return Err(err("injected post-append error"));
            }
            if fp == F::AfterJournalAppendCorruptProbeUnknown {
                use std::io::Write;
                let p = repo.git_common_dir.join("vwt/ops-journal.jsonl");
                fs::OpenOptions::new()
                    .append(true)
                    .open(&p)
                    .and_then(|mut f| f.write_all(b"broken\n"))
                    .map_err(|e| WtError::io(p, e))?;
                return Err(err("injected journal corruption"));
            }
            Ok(())
        },
    )
}

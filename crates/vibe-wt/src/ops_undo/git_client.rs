#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;

pub(super) fn undo_git_client(
    repo: &RepoContext,
    paths: &Paths,
    e: &JournalEntry,
    lock: Option<&JournalLockGuard>,
    dry: bool,
) -> WtResult<()> {
    let payload = e
        .git_client_payload
        .as_ref()
        .ok_or_else(|| err("missing git client payload"))?;
    if matches!(e.verb, CherryPick | Pull | Revert | Reset | StashDrop) {
        let p = need(e.worktree_path.as_deref())?;
        if !paths.contains(&canonicalize_with_parents(p))
            || (!dry && lock.is_none())
            || canonicalize_with_parents(&RepoContext::discover(p)?.git_common_dir)
                != canonicalize_with_parents(&repo.git_common_dir)
        {
            return Err(err("wrong history undo context"));
        }
        undo_history(repo, p, e, payload, lock, dry)?;
        if !dry {
            crate::git_client::reanchor::refresh_checkout(p)?;
        }
        return Ok(());
    }
    if let GitClientUndoPayload::TagCreate { worktree_path, .. }
    | GitClientUndoPayload::TagDelete { worktree_path, .. } = payload
    {
        if !paths.contains(&canonicalize_with_parents(worktree_path)) || (!dry && lock.is_none()) {
            return Err(err("missing existing tag undo lock context"));
        }
        return undo_tag(repo, worktree_path, e, payload, dry);
    }
    if let GitClientUndoPayload::Rollback {
        rollback_id,
        worktree_path,
        ..
    } = payload
    {
        if e.verb != Rollback {
            return Err(err("rollback verb/payload mismatch"));
        }
        if !paths.contains(&canonicalize_with_parents(worktree_path)) || (!dry && lock.is_none()) {
            return Err(err("missing existing undo lock context"));
        }
        crate::ops_trash::restore_rollback_snapshot_with_held_lease(
            &repo.git_common_dir,
            rollback_id,
            worktree_path,
            dry,
        )?;
        if !dry {
            crate::git_client::reanchor::refresh_checkout(worktree_path)?;
        }
        return Ok(());
    }
    let GitClientUndoPayload::Commit {
        before_oid,
        after_oid,
        branch,
        worktree_path,
        amended,
        ..
    } = payload
    else {
        return Err(err("unsupported git client payload"));
    };
    if !matches!((&e.verb, amended), (Commit, false) | (Amend, true)) {
        return Err(err("commit verb/payload mismatch"));
    }
    if !paths.contains(&canonicalize_with_parents(worktree_path)) || (!dry && lock.is_none()) {
        return Err(err("missing existing undo lock context"));
    }
    let attached = repo.git(worktree_path, &["symbolic-ref", "-q", "HEAD"])?;
    if !attached.success && attached.status_code != Some(1) {
        return Err(err(String::from_utf8_lossy(&attached.stderr)));
    }
    let attached = attached.success.then(|| attached.stdout_trimmed());
    if &attached != branch {
        return Err(err("worktree branch attachment changed"));
    }
    if repo.git_checked(worktree_path, &["rev-parse", "HEAD^{commit}"])? != *after_oid {
        return Err(err("HEAD drifted after the recorded commit"));
    }
    let restore = crate::git_client::undo_index::Restore::prepare(
        &repo.git_common_dir,
        worktree_path,
        &e.op_id,
        after_oid,
        before_oid.as_deref(),
        branch.as_deref(),
        dry,
    )?;
    let store = family::FamilyStore::new(&repo.git_common_dir);
    let doc = store.read()?;
    if dry {
        return Ok(());
    }
    let reference = branch.as_deref().unwrap_or("HEAD");
    if let Some(before) = before_oid {
        repo.git_checked(worktree_path, &["update-ref", reference, before, after_oid])?;
    } else {
        if branch.is_none() {
            return Err(err("cannot restore an unborn detached HEAD"));
        }
        repo.git_checked(worktree_path, &["update-ref", "-d", reference, after_oid])?;
    }
    let publish = (|| {
        if doc
            .places
            .values()
            .any(|p| Path::new(&p.path) == worktree_path)
        {
            publish(
                &repo.git_common_dir,
                worktree_path,
                before_oid.as_deref().unwrap_or_default(),
                branch.as_deref(),
            )?;
        }
        restore.publish(worktree_path)
    })();
    if let Err(error) = publish {
        let zero = "0".repeat(after_oid.len());
        repo.git_checked(
            worktree_path,
            &[
                "update-ref",
                reference,
                after_oid,
                before_oid.as_deref().unwrap_or(&zero),
            ],
        )?;
        store.change(|d| {
            for (id, place) in &doc.places {
                if Path::new(&place.path) == worktree_path {
                    d.places.insert(id.clone(), place.clone());
                }
            }
            Ok(())
        })?;
        return Err(error);
    }
    // Restore::publish already restored the exact pre-commit layout. Projecting
    // residual edits here would invalidate the preceding commit's undo record.
    Ok(())
}
fn undo_tag(
    repo: &RepoContext,
    root: &Path,
    e: &JournalEntry,
    payload: &GitClientUndoPayload,
    dry: bool,
) -> WtResult<()> {
    let (name, reference, oid, remove) = match (&e.verb, payload) {
        (
            TagCreate,
            GitClientUndoPayload::TagCreate {
                name,
                ref_name,
                target_oid,
                ..
            },
        ) => (name, ref_name, target_oid, true),
        (
            TagDelete,
            GitClientUndoPayload::TagDelete {
                name,
                ref_name,
                object_oid,
                backup_ref,
                ..
            },
        ) => {
            if !backup_ref.starts_with("refs/vwt/backup/") || !e.backup_refs.contains(backup_ref) {
                return Err(err("missing recorded tag backup"));
            }
            (name, ref_name, object_oid, false)
        }
        _ => return Err(err("tag verb/payload mismatch")),
    };
    if oid.len() != 40 || !oid.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(err("invalid tag OID"));
    }
    let context = RepoContext::discover(root)?;
    if canonicalize_with_parents(&context.git_common_dir)
        != canonicalize_with_parents(&repo.git_common_dir)
    {
        return Err(err("tag repository changed"));
    }
    let state = crate::git_client::tags::tag_state(repo, root, name, reference)?;
    if remove {
        if state.as_ref() != Some(oid) {
            return Err(err("tag changed since creation"));
        }
        if !dry {
            repo.git_checked(root, &["update-ref", "--no-deref", "-d", reference, oid])?;
        }
    } else {
        if state.is_some() {
            return Err(err("tag has been recreated"));
        }
        repo.git_checked(root, &["--no-optional-locks", "cat-file", "-e", oid])?;
        if !dry {
            repo.git_checked(root, &["update-ref", "--no-deref", reference, oid, ""])?;
        }
    }
    Ok(())
}

use crate::git_client::{ConflictSet, check_obstructions, history_ops::attachment};
use crate::shelf::{ShelfRestoreOutcome, ShelfStore};
fn undo_history(
    r: &RepoContext,
    p: &Path,
    e: &JournalEntry,
    payload: &GitClientUndoPayload,
    lock: Option<&JournalLockGuard>,
    dry: bool,
) -> WtResult<()> {
    use GitClientUndoPayload as P;
    let c = &r.git_common_dir;
    let backup = |reference: &str, oid: &str| -> WtResult<()> {
        if !reference.starts_with("refs/vwt/backup/")
            || !e.backup_refs.iter().any(|b| b == reference)
            || r.git_checked(p, &["rev-parse", "--verify", reference])? != oid
        {
            return Err(err("history backup missing or changed"));
        }
        r.git_checked(p, &["cat-file", "-e", oid])?;
        Ok(())
    };
    if let P::StashDrop {
        oid,
        backup_ref,
        message,
        ..
    } = payload
    {
        backup(backup_ref, oid)?;
        if !dry {
            r.git_checked(p, &["stash", "store", "-m", message, oid])?;
        }
        return Ok(());
    }
    let before = need(e.before_oid.as_deref())?;
    let after = need(e.after_oid.as_deref())?;
    let branch = &e.branch;
    let (mode, shelf_id, prior_index_tree, reference) = match payload {
        P::Reset {
            mode,
            shelf_id,
            prior_index_tree,
            backup_ref,
            ..
        } => (
            mode.as_str(),
            shelf_id.clone(),
            prior_index_tree.clone(),
            backup_ref,
        ),
        P::Pull { backup_ref, .. }
        | P::CherryPick { backup_ref, .. }
        | P::Revert { backup_ref, .. } => ("hard", None, None, backup_ref),
        _ => return Err(err("invalid history payload")),
    };
    backup(reference, before)?;
    if &attachment(r, p)? != branch {
        return Err(err("branch attachment changed"));
    }
    let set = ConflictSet::inspect(r, p)?;
    if set.in_progress.is_some() || set.other_in_progress_op.is_some() || !set.entries.is_empty() {
        return Err(err("active operation prevents history undo"));
    }
    let head = r.git_checked(p, &["rev-parse", "HEAD^{commit}"])?;
    let pending = read_reset_undo(c)?;
    let fresh = pending.is_none();
    use ResetUndoStage::*;
    let mut m = PendingResetUndoMarker {
        op_id: e.op_id.clone(),
        worktree_path: p.into(),
        branch: branch.clone(),
        before_oid: before.into(),
        after_oid: after.into(),
        mode: mode.into(),
        shelf_id,
        prior_index_tree,
        stage: Started,
    };
    if let Some(saved) = pending {
        m.stage = saved.stage;
        if m != saved || e.verb != Reset {
            return Err(err("reset undo marker mismatch"));
        }
    }
    let store = ShelfStore::new(c);
    let save =
        |m: &PendingResetUndoMarker| journal::json(&c.join("vwt/pending-reset-undo.json"), m);
    let reference = branch.as_deref().unwrap_or("HEAD");
    let cas = |to: &str, from: &str| r.git_checked(p, &["update-ref", reference, to, from]);
    if m.stage == Started {
        if head != after && (fresh || head != before) {
            return Err(err("HEAD drift since history operation"));
        }
        match mode {
            "hard" => {
                // A crash immediately after CAS leaves both tracked layers at the old tip.
                let clean = |oid: &str| -> WtResult<bool> {
                    Ok(r.git(
                        p,
                        &[
                            "--no-optional-locks",
                            "diff",
                            "--cached",
                            "--quiet",
                            oid,
                            "--",
                        ],
                    )?
                    .success
                        && r.git(p, &["--no-optional-locks", "diff", "--quiet", "--"])?
                            .success)
                };
                if !(clean(after)? || (!fresh && head == before && clean(before)?)) {
                    return Err(err("tracked changes prevent undo"));
                }
                check_obstructions(r, p, before)?;
                if let Some(id) = &m.shelf_id {
                    if store.read_manifest(id)?.base_oid != before {
                        return Err(err("reset shelf base mismatch"));
                    }
                    store.preflight_reset_undo(r, p, id)?;
                }
            }
            "mixed" => {
                if !r
                    .git(
                        p,
                        &[
                            "--no-optional-locks",
                            "diff",
                            "--cached",
                            "--quiet",
                            after,
                            "--",
                        ],
                    )?
                    .success
                {
                    return Err(err("staged changes prevent mixed reset undo"));
                }
                if let Some(tree) = &m.prior_index_tree {
                    r.git_checked(p, &["cat-file", "-e", &format!("{tree}^{{tree}}")])?;
                }
            }
            "soft" => (),
            _ => return Err(err("unknown reset mode")),
        }
        if dry {
            return Ok(());
        }
        if fresh && e.verb == Reset {
            save(&m)?;
        }
        if mode != "soft" {
            super::subtree_own::capture_undo(r, p, Some(&e.op_id));
        }
        if head == after {
            cas(before, after)?;
        }
        let restore = (|| -> WtResult<()> {
            if mode == "mixed" {
                if let Some(tree) = &m.prior_index_tree {
                    r.git_checked(p, &["read-tree", tree])?;
                } else {
                    r.git_checked(p, &["reset", "--mixed", before])?;
                }
            }
            if mode == "hard" {
                r.git_checked(p, &["reset", "--hard", before])?;
                if let Some(id) = &m.shelf_id
                    && !matches!(
                        store.unshelve_for_reset_undo(r, p, id, false)?,
                        ShelfRestoreOutcome::Applied { .. }
                    )
                {
                    return Err(err("reset shelf restore conflict"));
                }
            }
            Ok(())
        })();
        if e.verb != Reset {
            if let Err(failure) = restore.and_then(|_| publish(c, p, before, branch.as_deref())) {
                check_obstructions(r, p, after)?;
                cas(after, before)?;
                r.git_checked(p, &["reset", "--hard", after])?;
                return Err(failure);
            }
            return Ok(());
        }
        restore?;
        m.stage = Restored;
        save(&m)?;
    } else if head != before {
        return Err(err("HEAD changed after reset restoration"));
    }
    if dry {
        return Ok(());
    }
    if m.stage == Restored {
        publish(c, p, before, branch.as_deref())?;
        stamp(c, need(lock)?, e)?;
        m.stage = Stamped;
        save(&m)?;
    } else if e.undone_at_ms.is_none() {
        return Err(err("reset stamp missing"));
    }
    if let Some(id) = &m.shelf_id
        && store.shelves_dir().join(id).try_exists().map_err(err)?
    {
        store.drop_shelf(r, id)?;
    }
    clear_session(c, "pending-reset-undo")
}
fn publish(c: &Path, p: &Path, oid: &str, branch: Option<&str>) -> WtResult<()> {
    let store = family::FamilyStore::new(c);
    if store
        .read()?
        .places
        .values()
        .any(|v| Path::new(&v.path) == p)
    {
        store.change(|doc| {
            for place in doc.places.values_mut().filter(|v| Path::new(&v.path) == p) {
                place.head_cursor = Some(family::HeadCursor {
                    head_oid: Some(oid.into()),
                    attached_branch: branch.map(|b| family::display_branch_name(b).into()),
                    reflog_tip_entry: None,
                });
            }
            Ok(())
        })?;
    }
    Ok(())
}

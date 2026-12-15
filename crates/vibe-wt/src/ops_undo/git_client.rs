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
    let store = family::FamilyStore::new(&repo.git_common_dir);
    let doc = store.read()?;
    if doc
        .places
        .values()
        .any(|p| Path::new(&p.path) == worktree_path)
    {
        if let Err(error) = store.change(|doc| {
            for place in doc
                .places
                .values_mut()
                .filter(|p| Path::new(&p.path) == worktree_path)
            {
                place.head_cursor = Some(family::HeadCursor {
                    head_oid: before_oid.clone(),
                    attached_branch: branch
                        .as_deref()
                        .map(|b| family::display_branch_name(b).to_owned()),
                    reflog_tip_entry: None,
                });
            }
            Ok(())
        }) {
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
            return Err(error);
        }
    }
    Ok(())
}

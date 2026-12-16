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

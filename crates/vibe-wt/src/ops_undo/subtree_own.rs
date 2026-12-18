//! Shelf-preserving rewind and state fingerprints for own replay.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::{family::*, shelf::*};
use sha2::{Digest, Sha256};
use std::fs;

pub(crate) fn fingerprint(repo: &RepoContext, p: &Path) -> WtResult<String> {
    without_preview_writes(|| {
        let mut h = Sha256::new();
        let mut add = |b: &[u8]| {
            h.update((b.len() as u64).to_le_bytes());
            h.update(b);
        };
        for args in [
            vec!["ls-files", "--stage", "-z"],
            vec!["diff", "--binary", "--no-ext-diff", "--no-textconv", "--"],
        ] {
            let out = repo.git(p, &args)?;
            if !out.success {
                return Err(err("cannot fingerprint index/worktree"));
            }
            add(&out.stdout);
        }
        let names = repo.git(
            p,
            &[
                "ls-files",
                "--cached",
                "--others",
                "--exclude-standard",
                "-z",
            ],
        )?;
        if !names.success {
            return Err(err("cannot enumerate worktree"));
        }
        let paths: BTreeSet<_> = names
            .stdout
            .split(|b| *b == 0)
            .filter(|b| !b.is_empty())
            .collect();
        for name in paths {
            add(name);
            let name = std::str::from_utf8(name).map_err(err)?;
            let path = p.join(name);
            match fs::symlink_metadata(&path) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => add(b"missing"),
                Err(e) => return Err(WtError::io(&path, e)),
                Ok(m) if m.file_type().is_symlink() => {
                    add(b"link");
                    add(fs::read_link(&path)
                        .map_err(|e| WtError::io(&path, e))?
                        .as_os_str()
                        .as_encoded_bytes());
                }
                Ok(m) if m.is_file() => {
                    add(b"file");
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        add(&(m.permissions().mode() & 0o111).to_le_bytes());
                    }
                    add(&fs::read(&path).map_err(|e| WtError::io(&path, e))?);
                }
                _ => return Err(err("unsupported worktree entry in fingerprint")),
            }
        }
        Ok(format!("{:x}", h.finalize()))
    })
}
pub(super) fn preflight(repo: &RepoContext, p: &Path, b: &SubtreeBranchMoveUndo) -> WtResult<bool> {
    let Some(expected) = &b.restored_dirty_fingerprint else {
        return Ok(false);
    };
    if fingerprint(repo, p)? != *expected {
        return Err(err("dirty subtree checkout drift"));
    }
    Ok(true)
}
pub(super) fn capture_undo(repo: &RepoContext, p: &Path, id: Option<&str>) {
    crate::local_history::hooks::before_worktree_mutation(
        &repo.git_common_dir,
        p,
        &crate::WtEnv::from_process(),
        id,
        crate::local_history::HistoryReason::BeforeUndo,
        Some("undo"),
    );
}
pub(crate) fn clear_checkout(repo: &RepoContext, p: &Path, oid: &str) -> WtResult<()> {
    capture_undo(repo, p, None);
    repo.git_checked(p, &["reset", "--hard", oid])?;
    repo.git_checked(p, &["clean", "-fd"])?;
    Ok(())
}
pub(super) fn rewind(
    repo: &RepoContext,
    b: &SubtreeBranchMoveUndo,
    p: &Path,
    m: &mut PendingSubtreeUndoMarker,
    dry: bool,
    fp: SubtreeUndoFailpoint,
) -> WtResult<()> {
    let c = &repo.git_common_dir;
    let store = ShelfStore::new(c);
    let cur = checkouts::tip(repo, &b.branch)?;
    if cur.as_deref() != Some(&b.after_oid) && cur.as_deref() != Some(&b.before_oid) {
        return Err(err("dirty undo branch drift"));
    }
    if m.dirty_undo_restored.contains(&b.branch) {
        return Ok(());
    }
    if !m.dirty_undo_shelves.contains_key(&b.branch) {
        preflight(repo, p, b)?;
        if dry {
            return Ok(());
        }
        let shelf = store
            .shelve_worktree(repo, p, &b.branch, None, false)?
            .ok_or_else(|| err("expected dirty undo shelf"))?;
        m.dirty_undo_shelves
            .insert(b.branch.clone(), shelf.shelf_id);
        write_pending_subtree_undo(c, m)?;
    }
    if dry {
        return Ok(());
    }
    let sid = m.dirty_undo_shelves[&b.branch].clone();
    clear_checkout(
        repo,
        p,
        cur.as_deref().ok_or_else(|| err("missing undo tip"))?,
    )?;
    if fp == SubtreeUndoFailpoint::AfterDirtyCaptureClear {
        return Err(err("subtree undo interrupted at AfterDirtyCaptureClear"));
    }
    if cur.as_deref() != Some(&b.before_oid) {
        checkouts::cas(repo, &b.branch, &b.after_oid, &b.before_oid)?;
    }
    repo.git_checked(p, &["reset", "--hard", &b.before_oid])?;
    if fp == SubtreeUndoFailpoint::AfterDirtyRefRewind {
        return Err(err("subtree undo interrupted at AfterDirtyRefRewind"));
    }
    if let ShelfRestoreOutcome::Conflicted { .. } =
        store.unshelve_to_worktree(repo, p, &sid, false)?
    {
        FamilyStore::new(c).change(|d| {
            d.branches
                .get_mut(&local_branch_ref(&b.branch))
                .ok_or_else(|| err("missing dirty branch"))?
                .shelf_id = Some(sid.clone());
            Ok(())
        })?;
    }
    m.dirty_undo_restored.insert(b.branch.clone());
    m.completed_refs.insert(b.branch.clone());
    write_pending_subtree_undo(c, m)
}
pub(super) fn cleanup(repo: &RepoContext, m: &mut PendingSubtreeUndoMarker) -> WtResult<()> {
    if !m.journal_stamped {
        return Err(err("dirty undo cleanup before journal stamp"));
    }
    let c = &repo.git_common_dir;
    let doc = FamilyStore::new(c).read()?;
    let store = ShelfStore::new(c);
    for (branch, sid) in m.dirty_undo_shelves.clone() {
        if !doc
            .branches
            .values()
            .any(|b| b.shelf_id.as_deref() == Some(&sid))
        {
            match fs::symlink_metadata(store.shelves_dir().join(&sid)) {
                Ok(_) => store.drop_shelf(repo, &sid)?,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    if crate::ops_merge::resolve_ref_commit(repo, &format!("refs/vwt/shelf/{sid}"))?
                        .is_some()
                    {
                        return Err(err("missing undo shelf retains GC pin"));
                    }
                }
                Err(e) => return Err(WtError::io(store.shelves_dir(), e)),
            }
        }
        m.dirty_undo_shelves.remove(&branch);
        write_pending_subtree_undo(c, m)?;
    }
    Ok(())
}

pub(super) fn ignored(repo: &RepoContext, p: &Path) -> WtResult<()> {
    let out = repo.git_checked(
        p,
        &[
            "--no-optional-locks",
            "status",
            "--porcelain=v1",
            "-z",
            "--ignored=matching",
        ],
    )?;
    for row in out.split('\0').filter_map(|s| s.strip_prefix("!! ")) {
        if !matches!(
            row.trim_end_matches('/'),
            "target" | "node_modules" | ".cache"
        ) {
            return Err(super::err(format!("unexpected ignored file: {row}")));
        }
    }
    Ok(())
}

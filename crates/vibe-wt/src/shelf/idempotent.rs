//! Resume only paths matching the captured or planned states; preserve foreign edits.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use capture::{delta, disk, index_tree, snapshot, write_disk, write_tree_path};
use index_lock::{RealIndexLock, index_path};
use std::collections::BTreeSet;
type Iso<'a> = Option<(&'a Path, &'a Path)>;
fn tree_entry(
    root: &Path,
    item: Option<&(String, String)>,
    iso: Iso<'_>,
) -> WtResult<ShelfEntryKind> {
    match item {
        Some((mode, oid)) => entry(mode, &checked(root, None, iso, &["cat-file", "blob", oid])?),
        None => Ok(ShelfEntryKind::Deleted),
    }
}
fn capture_refusal(root: &Path, sid: &str) -> WtError {
    WtError::SafetyGate {
        gate: "interrupted-shelf-capture-modified".into(),
        path: root.into(),
        reason: format!(
            "worktree modified after interrupted shelf capture; shelf `{sid}` is preserved"
        ),
    }
}
fn conflict(path: &str) -> ShelfRestoreOutcome {
    ShelfRestoreOutcome::Conflicted {
        conflicts: vec![ShelfConflict {
            path: path.into(),
            kind: ShelfConflictKind::DestinationDirty,
            detail: "destination differs from both recovery states".into(),
        }],
    }
}
impl ShelfStore {
    /// Capture with a durable operation-bound ID and resume interrupted clearing.
    /// ```
    /// let _ = vibe_wt::ShelfStore::shelve_worktree_with_id;
    /// ```
    pub fn shelve_worktree_with_id(
        &self,
        repo: &RepoContext,
        root: &Path,
        branch: &str,
        place: Option<&str>,
        clear_after: bool,
        sid: &str,
        hooks: ShelfCaptureHooks<'_>,
    ) -> WtResult<Option<ShelfManifest>> {
        storage::id(sid)?;
        let lease = self.acquire_shelves_lock()?;
        let dir = self.shelves_dir().join(sid);
        if !dir.join("manifest.json").exists() {
            crate::ops_trash::remove_tree_nofollow(
                &self.shelves_dir().join(format!(".staging-{sid}")),
            )?;
            return self.shelve_worktree_locked(
                &lease,
                repo,
                root,
                branch,
                place,
                clear_after,
                Some(sid),
                hooks,
            );
        }
        let m = self.read_manifest(sid)?;
        if repo.git_common_dir != self.common_dir || m.branch != branch || head(root)? != m.base_oid
        {
            return Err(capture_refusal(root, sid));
        }
        if !clear_after {
            return Ok(Some(m));
        }
        let lock = RealIndexLock::acquire(root)?;
        let real = index_path(root)?;
        let base = tree(root, &m.base_oid, None)?;
        let live = index_tree(root, &real)?;
        let snap = snapshot(root, &real)?;
        let changed: BTreeSet<_> = m
            .staged_entries
            .iter()
            .chain(&m.working_entries)
            .chain(&m.untracked_entries)
            .map(|e| e.path.clone())
            .collect();
        for p in delta(&base, &live) {
            let actual = tree_entry(root, live.get(&p), None)?;
            if !m
                .staged_entries
                .iter()
                .any(|e| e.path == p && e.entry == actual)
            {
                return Err(capture_refusal(root, sid));
            }
        }
        for p in snap.keys().chain(changed.iter()) {
            if !changed.contains(p) {
                return Err(capture_refusal(root, sid));
            }
            let captured = m
                .untracked_entries
                .iter()
                .chain(&m.working_entries)
                .chain(&m.staged_entries)
                .find(|e| &e.path == p)
                .ok_or_else(|| capture_refusal(root, sid))?;
            let actual = disk(root, p)?.0;
            if actual != captured.entry && actual != tree_entry(root, base.get(p), None)? {
                return Err(capture_refusal(root, sid));
            }
        }
        let tmp = tempfile::tempdir().map_err(|e| WtError::io(root, e))?;
        let next = tmp.path().join("clean");
        checked(root, Some(&next), None, &["read-tree", &m.base_oid])?;
        for p in &changed {
            write_tree_path(root, p, base.get(p), None)?;
        }
        checked(
            root,
            Some(&next),
            None,
            &["update-index", "-q", "--refresh"],
        )?;
        lock.commit_from_temp_index(&next)?;
        if let (Some(id), Some(snap)) = (place, m.changelists.as_ref()) {
            crate::git_client::ChangelistStore::new(&self.common_dir).clear_place_checked(
                id,
                None,
                Some(snap),
            )?;
        }
        Ok(Some(m))
    }
    /// Recognize completed or partial restores without overwriting subsequent edits.
    /// ```
    /// let _ = vibe_wt::ShelfStore::unshelve_idempotent_for_recovery;
    /// ```
    pub fn unshelve_idempotent_for_recovery(
        &self,
        repo: &RepoContext,
        root: &Path,
        sid: &str,
        expected: &str,
    ) -> WtResult<ShelfRestoreOutcome> {
        let _lease = self.acquire_shelves_lock()?;
        let m = self.read_manifest(sid)?;
        if repo.git_common_dir != self.common_dir || head(root)? != expected {
            return Err(invalid("recovery destination HEAD changed"));
        }
        let dir = self.shelves_dir().join(sid);
        let tmp = tempfile::tempdir().map_err(|e| WtError::io(root, e))?;
        let objects = tmp.path().join("objects");
        directory(&objects)?;
        let alt = self.common_dir.join("objects");
        let iso = Some((objects.as_path(), alt.as_path()));
        let st = restore::layer_tree(
            root,
            &m.base_oid,
            &m.staged_entries,
            &dir,
            &tmp.path().join("st"),
            iso,
        )?;
        let wt = restore::layer_tree(
            root,
            &st,
            &m.working_entries,
            &dir,
            &tmp.path().join("wt"),
            iso,
        )?;
        let dest_oid = line(&checked(
            root,
            None,
            None,
            &["rev-parse", &format!("{expected}^{{tree}}")],
        )?)?;
        let mut conflicts = vec![];
        let staged_oid = if m.staged_entries.is_empty() {
            Some(dest_oid.clone())
        } else if expected == m.base_oid {
            Some(st.clone())
        } else {
            restore::merge(
                root,
                &m.base_oid,
                expected,
                &st,
                iso,
                ShelfConflictKind::StagedMergeConflict,
                &mut conflicts,
            )?
        };
        let working_oid = if m.working_entries.is_empty() {
            staged_oid.clone()
        } else if expected == m.base_oid {
            Some(wt)
        } else {
            restore::merge(
                root,
                &st,
                staged_oid.as_deref().unwrap_or(&dest_oid),
                &wt,
                iso,
                ShelfConflictKind::WorkingApplyConflict,
                &mut conflicts,
            )?
        };
        if !conflicts.is_empty() {
            return Ok(ShelfRestoreOutcome::Conflicted { conflicts });
        }
        let dest = tree(root, &dest_oid, iso)?;
        let staged = tree(
            root,
            staged_oid
                .as_deref()
                .ok_or_else(|| invalid("missing staged tree"))?,
            iso,
        )?;
        let working = tree(
            root,
            working_oid
                .as_deref()
                .ok_or_else(|| invalid("missing working tree"))?,
            iso,
        )?;
        let sd = delta(&dest, &staged);
        let wd = delta(&staged, &working);
        let paths: BTreeSet<_> = sd
            .union(&wd)
            .cloned()
            .chain(m.untracked_entries.iter().map(|e| e.path.clone()))
            .collect();
        let lock = RealIndexLock::acquire(root)?;
        let real = index_path(root)?;
        let live = index_tree(root, &real)?;
        for p in delta(&dest, &live) {
            if live.get(&p) != staged.get(&p) {
                return Ok(conflict(&p));
            }
        }
        let snap = snapshot(root, &real)?;
        if let Some(p) = snap.keys().find(|p| !paths.contains(*p)) {
            return Ok(conflict(p));
        }
        let mut remaining = BTreeSet::new();
        for p in &paths {
            let wanted = match m.untracked_entries.iter().find(|e| &e.path == p) {
                Some(u) => u.entry.clone(),
                None => tree_entry(root, working.get(p), iso)?,
            };
            let actual = match disk(root, p) {
                Ok((e, _)) => e,
                Err(_) => return Ok(conflict(p)),
            };
            if actual != wanted {
                if actual != tree_entry(root, dest.get(p), iso)? {
                    return Ok(conflict(p));
                }
                remaining.insert(p.clone());
            }
        }
        if live == staged && remaining.is_empty() {
            return Ok(ShelfRestoreOutcome::Applied {
                restored_paths: paths.len(),
            });
        }
        let collisions =
            restore::collisions(root, &real, &dest, &staged, &working, &remaining, &[])?;
        if !collisions.is_empty() {
            return Ok(ShelfRestoreOutcome::Conflicted {
                conflicts: collisions,
            });
        }
        let next = tmp.path().join("next");
        checked(root, Some(&next), None, &["read-tree", &dest_oid])?;
        for p in &sd {
            if let Some((_, oid)) = staged.get(p) {
                let bytes = checked(root, None, iso, &["cat-file", "blob", oid])?;
                let file = tmp.path().join(format!("import-{}", digest(p.as_bytes())));
                save(&file, &bytes)?;
                checked(
                    root,
                    None,
                    None,
                    &[
                        "hash-object",
                        "-w",
                        "--no-filters",
                        file.to_str()
                            .ok_or_else(|| invalid("non-UTF8 temporary path"))?,
                    ],
                )?;
            }
            restore::apply_index(root, &next, p, staged.get(p), None)?;
        }
        for p in &remaining {
            if let Some(u) = m.untracked_entries.iter().find(|e| &e.path == p) {
                write_disk(root, p, &u.entry, &blob(&dir, &u.entry)?)?;
            } else {
                write_tree_path(root, p, working.get(p), iso)?;
            }
        }
        lock.commit_from_temp_index(&next)?;
        Ok(ShelfRestoreOutcome::Applied {
            restored_paths: paths.len(),
        })
    }
}

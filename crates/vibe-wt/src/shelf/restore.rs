#![deny(unsafe_code)]
//! Total isolated three-way planning followed by a lock-continuous commit phase.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
use super::*;
use capture::{delta, recovery, write_disk, write_tree_path};
use index_lock::{RealIndexLock, index_path};
use std::collections::BTreeSet;
type Iso<'a> = Option<(&'a Path, &'a Path)>;
fn conflict(path: &str, kind: ShelfConflictKind, detail: &str) -> ShelfConflict {
    ShelfConflict {
        path: path.into(),
        kind,
        detail: detail.into(),
    }
}
pub(super) fn clean(root: &Path, index: &Path) -> WtResult<bool> {
    Ok(checked(
        root,
        Some(index),
        None,
        &["diff", "--cached", "--name-only", "-z", "HEAD", "--"],
    )?
    .is_empty()
        && checked(
            root,
            Some(index),
            None,
            &["diff-files", "--name-only", "-z", "--"],
        )?
        .is_empty())
}
pub(super) fn apply_index(
    root: &Path,
    index: &Path,
    path: &str,
    item: Option<&(String, String)>,
    iso: Iso<'_>,
) -> WtResult<()> {
    if let Some((mode, oid)) = item {
        checked(
            root,
            Some(index),
            iso,
            &[
                "update-index",
                "--add",
                "--cacheinfo",
                &format!("{mode},{oid},{path}"),
            ],
        )?;
    } else {
        checked(
            root,
            Some(index),
            iso,
            &["update-index", "--force-remove", "--", path],
        )?;
    }
    Ok(())
}
pub(super) fn layer_tree(
    root: &Path,
    base: &str,
    layer: &[ShelfLayerEntry],
    dir: &Path,
    index: &Path,
    iso: Iso<'_>,
) -> WtResult<String> {
    if layer.is_empty() {
        return line(&checked(
            root,
            None,
            iso,
            &["rev-parse", "--verify", &format!("{base}^{{tree}}")],
        )?);
    }
    checked(root, Some(index), iso, &["read-tree", base])?;
    for e in layer {
        let item = if let Some(h) = hash(&e.entry) {
            let p = dir.join("blobs").join(h);
            let oid = line(&checked(
                root,
                Some(index),
                iso,
                &[
                    "hash-object",
                    "-w",
                    "--no-filters",
                    p.to_str().ok_or_else(|| invalid("non-UTF-8 blob path"))?,
                ],
            )?)?;
            let mode = match e.entry {
                ShelfEntryKind::Symlink { .. } => "120000",
                ShelfEntryKind::RegularFile {
                    executable: true, ..
                } => "100755",
                _ => "100644",
            };
            Some((mode.into(), oid))
        } else {
            None
        };
        apply_index(root, index, &e.path, item.as_ref(), iso)?;
    }
    line(&checked(root, Some(index), iso, &["write-tree"])?)
}
pub(super) fn merge(
    root: &Path,
    base: &str,
    onto: &str,
    other: &str,
    iso: Iso<'_>,
    kind: ShelfConflictKind,
    conflicts: &mut Vec<ShelfConflict>,
) -> WtResult<Option<String>> {
    let args = [
        "merge-tree",
        "--write-tree",
        "--messages",
        "-z",
        &format!("--merge-base={base}"),
        onto,
        other,
    ];
    let out = git(root, None, iso, &args)?;
    match out.status_code {
        Some(0) => Ok(Some(
            text(out.stdout.split(|b| *b == 0).next().unwrap_or_default())?
                .trim()
                .into(),
        )),
        Some(1) => {
            let mut paths = BTreeSet::new();
            for record in out
                .stdout
                .split(|b| *b == 0)
                .skip(1)
                .take_while(|r| !r.is_empty())
            {
                if let Some((_, p)) = text(record)?.split_once('\t') {
                    paths.insert(p.to_owned());
                }
            }
            if paths.is_empty() {
                paths.insert(String::new());
            }
            for p in paths {
                conflicts.push(conflict(&p, kind.clone(), "three-way merge conflict"));
            }
            Ok(None)
        }
        code => Err(WtError::Git {
            args: args.join(" "),
            stderr: String::from_utf8_lossy(&out.stderr).into(),
            code,
        }),
    }
}
fn paths(root: &Path, index: &Path, ignored: bool) -> WtResult<BTreeSet<String>> {
    let mut args = vec!["ls-files", "--others", "--exclude-standard", "-z"];
    if ignored {
        args.push("--ignored");
    }
    let bytes = checked(root, Some(index), None, &args)?;
    bytes
        .split(|b| *b == 0)
        .filter(|r| !r.is_empty())
        .map(|r| Ok(text(r)?.into()))
        .collect()
}
fn overlaps(set: &BTreeSet<String>, p: &str) -> bool {
    set.iter()
        .any(|q| p == q || p.starts_with(&format!("{q}/")) || q.starts_with(&format!("{p}/")))
}
pub(super) fn collisions(
    root: &Path,
    index: &Path,
    dest: &Tree,
    staged: &Tree,
    working: &Tree,
    writes: &BTreeSet<String>,
    untracked: &[ShelfLayerEntry],
) -> WtResult<Vec<ShelfConflict>> {
    let others = paths(root, index, false)?;
    let ignored = paths(root, index, true)?;
    let mut conflicts = vec![];
    for p in writes.iter().chain(untracked.iter().map(|u| &u.path)) {
        let is_untracked = untracked.iter().any(|u| &u.path == p);
        if parents(root, p).is_err() || meta(&root.join(p))?.is_some_and(|m| m.is_dir()) {
            conflicts.push(conflict(
                p,
                ShelfConflictKind::TypeCollision,
                "non-directory ancestor or directory leaf",
            ));
        }
        if is_untracked && (staged.contains_key(p) || working.contains_key(p)) {
            conflicts.push(conflict(
                p,
                ShelfConflictKind::TypeCollision,
                "untracked payload overlaps restored tracked file",
            ));
        } else if !(is_untracked && dest.contains_key(p)) {
            if overlaps(&others, p) {
                conflicts.push(conflict(
                    p,
                    ShelfConflictKind::UntrackedCollision,
                    "destination untracked entry",
                ));
            }
            if overlaps(&ignored, p) {
                conflicts.push(conflict(
                    p,
                    ShelfConflictKind::IgnoredCollision,
                    "destination ignored entry",
                ));
            }
        }
    }
    Ok(conflicts)
}
pub(super) fn copy_index(root: &Path, target: &Path) -> WtResult<()> {
    let p = index_path(root)?;
    if check(&p, false)? {
        save(target, &read(&p)?)?;
    }
    Ok(())
}
impl ShelfStore {
    /// Restore all layers, retaining the shelf on conflict or failure.
    /// ```
    /// let _ = vibe_wt::shelf::ShelfStore::unshelve_to_worktree;
    /// ```
    pub fn unshelve_to_worktree(
        &self,
        repo: &RepoContext,
        worktree: &Path,
        shelf_id: &str,
        remove_shelf_on_success: bool,
    ) -> WtResult<ShelfRestoreOutcome> {
        self.unshelve_to_worktree_with_hook(repo, worktree, shelf_id, remove_shelf_on_success, None)
    }
    /// Restore with a destination drift probe before acquiring the final index lease.
    /// ```
    /// let _ = vibe_wt::shelf::ShelfStore::unshelve_to_worktree_with_hook;
    /// ```
    pub fn unshelve_to_worktree_with_hook(
        &self,
        repo: &RepoContext,
        worktree: &Path,
        shelf_id: &str,
        remove_shelf_on_success: bool,
        before_lock_commit_hook: Option<&dyn Fn()>,
    ) -> WtResult<ShelfRestoreOutcome> {
        let _lease = self.acquire_shelves_lock()?;
        let m = self.read_manifest(shelf_id)?;
        self.restore_locked(
            repo,
            worktree,
            m,
            remove_shelf_on_success,
            before_lock_commit_hook,
        )
    }
    fn reset_manifest(
        &self,
        repo: &RepoContext,
        worktree: &Path,
        id: &str,
    ) -> WtResult<ShelfManifest> {
        // read_manifest authenticates every layer entry with storage::blob.
        let mut m = self.read_manifest(id)?;
        repo.git_checked(
            worktree,
            &[
                "--no-optional-locks",
                "cat-file",
                "-e",
                &format!("{}^{{commit}}", m.base_oid),
            ],
        )?;
        for e in std::mem::take(&mut m.untracked_entries) {
            let (actual, _) = capture::disk(worktree, &e.path)?;
            if actual == ShelfEntryKind::Deleted {
                m.untracked_entries.push(e);
            } else if actual != e.entry {
                return Err(invalid(format!("untracked collision: {}", e.path)));
            }
        }
        Ok(m)
    }
    pub(crate) fn preflight_reset_undo(
        &self,
        repo: &RepoContext,
        worktree: &Path,
        shelf_id: &str,
    ) -> WtResult<()> {
        self.reset_manifest(repo, worktree, shelf_id).map(|_| ())
    }
    pub(crate) fn unshelve_for_reset_undo(
        &self,
        repo: &RepoContext,
        worktree: &Path,
        shelf_id: &str,
        remove_on_success: bool,
    ) -> WtResult<ShelfRestoreOutcome> {
        let _lock = self.acquire_shelves_lock()?;
        let m = self.reset_manifest(repo, worktree, shelf_id)?;
        if head(worktree)? != m.base_oid {
            return Err(invalid("reset shelf base changed"));
        }
        self.restore_locked(repo, worktree, m, remove_on_success, None)
    }
    fn restore_locked(
        &self,
        repo: &RepoContext,
        worktree: &Path,
        m: ShelfManifest,
        remove_shelf_on_success: bool,
        before_lock_commit_hook: Option<&dyn Fn()>,
    ) -> WtResult<ShelfRestoreOutcome> {
        let shelf_id = m.shelf_id.as_str();
        if self.common_dir != repo.git_common_dir {
            return Err(invalid("different repository"));
        }
        let dir = self.shelves_dir().join(shelf_id);
        let tmp = tempfile::tempdir().map_err(|e| WtError::io(&dir, e))?;
        let dest_index = tmp.path().join("dest_index");
        copy_index(worktree, &dest_index)?;
        let dest_head_oid = head(worktree)?;
        let dest_head_tree = line(&checked(
            worktree,
            None,
            None,
            &[
                "rev-parse",
                "--verify",
                &format!("{dest_head_oid}^{{tree}}"),
            ],
        )?)?;
        if !clean(worktree, &dest_index)? {
            return Ok(ShelfRestoreOutcome::Conflicted {
                conflicts: vec![conflict(
                    "",
                    ShelfConflictKind::DestinationDirty,
                    "tracked destination is dirty",
                )],
            });
        }
        let objects = tmp.path().join("objects");
        directory(&objects)?;
        let alternate = self.common_dir.join("objects");
        let iso = Some((objects.as_path(), alternate.as_path()));
        let shelf_staged_tree = layer_tree(
            worktree,
            &m.base_oid,
            &m.staged_entries,
            &dir,
            &tmp.path().join("idx_shelf_staged"),
            iso,
        )?;
        let shelf_working_tree = layer_tree(
            worktree,
            &shelf_staged_tree,
            &m.working_entries,
            &dir,
            &tmp.path().join("idx_shelf_work"),
            iso,
        )?;
        let mut conflicts = vec![];
        let target_staged_tree = if m.staged_entries.is_empty() {
            Some(dest_head_tree.clone())
        } else if dest_head_oid == m.base_oid {
            Some(shelf_staged_tree.clone())
        } else {
            merge(
                worktree,
                &m.base_oid,
                &dest_head_oid,
                &shelf_staged_tree,
                iso,
                ShelfConflictKind::StagedMergeConflict,
                &mut conflicts,
            )?
        };
        let target_working_tree = if m.working_entries.is_empty() {
            target_staged_tree.clone()
        } else if dest_head_oid == m.base_oid {
            Some(shelf_working_tree.clone())
        } else {
            let merge_onto: &str = target_staged_tree
                .as_deref()
                .unwrap_or(dest_head_tree.as_str());
            let result = merge(
                worktree,
                &shelf_staged_tree,
                merge_onto,
                &shelf_working_tree,
                iso,
                ShelfConflictKind::WorkingApplyConflict,
                &mut conflicts,
            )?;
            if target_staged_tree.is_some() {
                result
            } else {
                None
            }
        };
        let dest = tree(worktree, &dest_head_tree, iso)?;
        let staged = tree(
            worktree,
            target_staged_tree.as_deref().unwrap_or(&dest_head_tree),
            iso,
        )?;
        let working = if let Some(t) = &target_working_tree {
            tree(worktree, t, iso)?
        } else {
            staged.clone()
        };
        let mut writes = BTreeSet::new();
        for (target, a, b, fallback) in [
            (&target_staged_tree, &dest, &staged, &m.staged_entries),
            (&target_working_tree, &staged, &working, &m.working_entries),
        ] {
            if target.is_some() {
                writes.extend(delta(a, b).into_iter().filter(|p| b.contains_key(p)));
            } else {
                writes.extend(
                    fallback
                        .iter()
                        .filter(|e| !matches!(e.entry, ShelfEntryKind::Deleted))
                        .map(|e| e.path.clone()),
                );
            }
        }
        conflicts.extend(collisions(
            worktree,
            &dest_index,
            &dest,
            &staged,
            &working,
            &writes,
            &m.untracked_entries,
        )?);
        if !conflicts.is_empty() {
            return Ok(ShelfRestoreOutcome::Conflicted { conflicts });
        }
        let (_staged_tree_oid, _working_tree_oid) = (
            target_staged_tree.ok_or_else(|| invalid("missing staged merge result"))?,
            target_working_tree.ok_or_else(|| invalid("missing working merge result"))?,
        );
        if let Some(h) = before_lock_commit_hook {
            h();
        }
        let lock = RealIndexLock::acquire(worktree)?;
        let recheck = tmp.path().join("dest_recheck_index");
        copy_index(worktree, &recheck)?;
        if head(worktree)? != dest_head_oid || !clean(worktree, &recheck)? {
            return Ok(ShelfRestoreOutcome::Conflicted {
                conflicts: vec![conflict(
                    "",
                    ShelfConflictKind::DestinationDirty,
                    "destination changed before commit",
                )],
            });
        }
        let conflicts = collisions(
            worktree,
            &recheck,
            &dest,
            &staged,
            &working,
            &writes,
            &m.untracked_entries,
        )?;
        if !conflicts.is_empty() {
            return Ok(ShelfRestoreOutcome::Conflicted { conflicts });
        }
        let staged_delta = delta(&dest, &staged);
        let working_delta = delta(&staged, &working);
        let next = tmp.path().join("next_real_index");
        crate::local_history::hooks::before_worktree_mutation(
            &self.common_dir,
            worktree,
            &crate::WtEnv::empty(),
            Some(shelf_id),
            crate::local_history::HistoryReason::BeforeRestore,
            Some("unshelve"),
        );
        let applied = (|| {
            checked(worktree, Some(&next), None, &["read-tree", &dest_head_tree])?;
            for p in &staged_delta {
                if let Some((_, oid)) = staged.get(p) {
                    let bytes = checked(worktree, None, iso, &["cat-file", "blob", oid])?;
                    let file = tmp.path().join(format!("import-{}", digest(p.as_bytes())));
                    save(&file, &bytes)?;
                    let imported = line(&checked(
                        worktree,
                        Some(&next),
                        None,
                        &[
                            "hash-object",
                            "-w",
                            "--no-filters",
                            file.to_str()
                                .ok_or_else(|| invalid("invalid temporary path"))?,
                        ],
                    )?)?;
                    if &imported != oid {
                        return Err(invalid("import object mismatch"));
                    }
                }
                apply_index(worktree, &next, p, staged.get(p), None)?;
                write_tree_path(worktree, p, staged.get(p), iso)?;
            }
            checked(
                worktree,
                Some(&next),
                None,
                &["update-index", "-q", "--refresh"],
            )?;
            for p in &working_delta {
                write_tree_path(worktree, p, working.get(p), iso)?;
            }
            for u in &m.untracked_entries {
                write_disk(worktree, &u.path, &u.entry, &blob(&dir, &u.entry)?)?;
            }
            lock.commit_from_temp_index(&next)
        })();
        applied.map_err(|e| recovery(shelf_id, e))?;
        if remove_shelf_on_success {
            self.drop_shelf_locked(repo, shelf_id)?;
        }
        Ok(ShelfRestoreOutcome::Applied {
            restored_paths: staged_delta.union(&working_delta).count() + m.untracked_entries.len(),
        })
    }
}

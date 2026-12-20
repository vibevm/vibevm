#![deny(unsafe_code)]
//! Selected shelf layers with isolated merge planning and durable publication.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::lease::{acquire_mutation_lease_guard, ensure_unleased_strict_readonly};
use crate::{git::audit::without_preview_writes, git_client::*};
use index_lock::RealIndexLock;
use std::collections::BTreeSet;

fn plural_hunks(n: usize) -> String {
    if n == 1 {
        "1 hunk".into()
    } else {
        format!("{n} hunks")
    }
}
pub(crate) fn hunk_summary(selections: &[HunkSelection], total: usize) -> String {
    let mut details = vec![];
    let whole = selections.iter().filter(|h| h.lines.is_none()).count();
    if whole > 0 {
        details.push(format!("{whole} of {}", plural_hunks(total)));
    }
    for h in selections {
        for r in h.lines.iter().flatten() {
            let (s, e, n) = (r.start + 1, r.end + 1, h.hunk_index + 1);
            details.push(if s == e {
                format!("line {s} of hunk {n}")
            } else {
                format!("lines {s}–{e} of hunk {n}")
            });
        }
    }
    details.join(", ")
}

fn validate(
    repo: &RepoContext,
    root: &Path,
    selection: &SelectionSet,
    paths: &[String],
    details: &mut BTreeMap<String, String>,
) -> WtResult<Vec<ChangeEntry>> {
    head(root)?;
    no_unmerged(root)?;
    let changes = ChangeTree::inspect(repo, root)?;
    paths
        .iter()
        .map(|p| {
            relative(p)?;
            parents(root, p)?;
            let e = changes
                .entries
                .iter()
                .find(|e| &e.rel_path == p)
                .ok_or_else(|| invalid(format!("not a changed leaf: {p}")))?;
            if e.is_submodule
                || e.is_dir
                || matches!(e.kind, ChangeKind::IgnoredOwn | ChangeKind::IgnoredCache)
            {
                return Err(invalid("selection requires ordinary changed files"));
            }
            if let Some(hs) = selection
                .hunk_selections()
                .get(p)
                .filter(|hs| !hs.is_empty())
            {
                if e.old_path.is_some()
                    || e.is_symlink
                    || matches!(e.old_mode, Some(0o120000 | 0o160000))
                    || matches!(e.new_mode, Some(0o120000 | 0o160000))
                    || e.kind == ChangeKind::Untracked
                    || !meta(&root.join(p))?.is_some_and(|m| m.is_file() && !m.is_symlink())
                {
                    return Err(invalid(
                        "partial shelving requires a tracked regular text file",
                    ));
                }
                let (a, b, hunks) =
                    inspect_raw_hunks(repo, root, Some("HEAD"), e.old_path.as_deref(), p)?;
                if a.contains(&0) || b.contains(&0) {
                    return Err(invalid("partial shelving refuses binary content"));
                }
                synthesize_partial_bytes(&a, &b, &hunks, hs)?;
                details.insert(p.clone(), hunk_summary(hs, hunks.len()));
            }
            Ok(e.clone())
        })
        .collect()
}
/// Save selected whole files or raw hunks before clearing any local bytes.
/// ```
/// let _ = vibe_wt::shelf::shelve_selected;
/// ```
pub fn shelve_selected(
    worktree_root: &Path,
    selection: &SelectionSet,
    known_paths: &[String],
    opts: &ShelveSelectedOptions,
) -> WtResult<SelectiveShelfReport> {
    let paths: Vec<String> = selection
        .resolve_selected_paths(known_paths)
        .into_iter()
        .map(str::to_owned)
        .collect();
    if paths.is_empty() {
        return Err(invalid("empty shelf selection"));
    }
    let mut report = SelectiveShelfReport {
        shelf_id: None,
        hunk_details: BTreeMap::new(),
        title: opts.title.clone(),
        partial_paths: paths
            .iter()
            .filter(|p| {
                selection
                    .hunk_selections()
                    .get(*p)
                    .is_some_and(|hs| !hs.is_empty())
            })
            .cloned()
            .collect(),
        shelved_paths: paths.clone(),
        keep_local: opts.keep_local,
        dry_run: opts.dry_run,
    };
    if opts.dry_run {
        return without_preview_writes(|| {
            let (repo, root) = selected_context(worktree_root)?;
            partial::check_busy(&root)?;
            ensure_unleased_strict_readonly(&repo.git_common_dir, &root, "retry shelve")?;
            validate(&repo, &root, selection, &paths, &mut report.hunk_details)?;
            Ok(report)
        });
    }
    let (repo, root) = selected_context(worktree_root)?;
    partial::check_busy(&root)?;
    let _lease = acquire_mutation_lease_guard(&repo.git_common_dir, &root, "retry shelve")?;
    let store = ShelfStore::new(&repo.git_common_dir);
    let _shelves = store.acquire_shelves_lock()?;
    let lock = partial::lock(&root)?;
    let entries = validate(&repo, &root, selection, &paths, &mut report.hunk_details)?;
    let base_oid = head(&root)?;
    let base = tree(&root, &base_oid, None)?;
    let tmp = tempfile::tempdir().map_err(|e| WtError::io(&root, e))?;
    let next = tmp.path().join("index");
    restore::copy_index(&root, &next)?;
    let indexed = capture::index_tree(&root, &next)?;
    let shelf_id = format!("shelf-{}", crate::ops_journal::next_op_id());
    let staging = tempfile::Builder::new()
        .prefix(".staging-")
        .tempdir_in(store.shelves_dir())
        .map_err(|e| WtError::io(store.shelves_dir(), e))?;
    directory(&staging.path().join("blobs"))?;
    let mut pin = create_owned_gc_pin(&repo.git_common_dir, &shelf_id, &base_oid)?;
    let place = selected_place(&repo, &root)?;
    let branch = git(
        &root,
        None,
        None,
        &["symbolic-ref", "--quiet", "--short", "HEAD"],
    )?;
    let mut m = ShelfManifest {
        partial_layers: BTreeMap::new(),
        partial_hunk_notes: report.hunk_details.clone(),
        title: opts.title.clone(),
        changelists: None,
        schema: SHELF_SCHEMA_VERSION,
        shelf_id: shelf_id.clone(),
        branch: if branch.success {
            line(&branch.stdout)?
        } else {
            "HEAD".into()
        },
        place_id: Some(place),
        base_oid,
        created_at_ms: chrono::Utc::now().timestamp_millis().max(0) as u64,
        staged_entries: vec![],
        working_entries: vec![],
        untracked_entries: vec![],
    };
    let mut updates = BTreeMap::new();
    let mut originals = BTreeMap::new();
    for e in &entries {
        let p = &e.rel_path;
        let disk = capture::disk(&root, p)?;
        originals.insert(p.clone(), disk.clone());
        if let Some(hs) = selection
            .hunk_selections()
            .get(p)
            .filter(|hs| !hs.is_empty())
        {
            let (a, b, hunks) =
                inspect_raw_hunks(&repo, &root, Some("HEAD"), e.old_path.as_deref(), p)?;
            let residual = partial::capture_partial(
                &repo,
                &root,
                staging.path(),
                &next,
                &mut m,
                p,
                &base,
                &indexed,
                &disk,
                &a,
                &b,
                &hunks,
                hs,
                !opts.keep_local,
            )?;
            updates.insert(p.clone(), residual);
            continue;
        }
        let layer = if e.kind == ChangeKind::Untracked {
            &mut m.untracked_entries
        } else {
            &mut m.working_entries
        };
        layer.push(ShelfLayerEntry {
            path: p.clone(),
            entry: store_disk(staging.path(), &disk.0, &disk.1)?,
        });
        updates.insert(p.clone(), tree_bytes(&root, base.get(p), None)?);
        for path in std::iter::once(p).chain(e.old_path.iter().filter(|old| *old != p)) {
            if indexed.get(path) != base.get(path) {
                let (kind, bytes) = tree_bytes(&root, indexed.get(path), None)?;
                m.staged_entries.push(ShelfLayerEntry {
                    path: path.clone(),
                    entry: store_disk(staging.path(), &kind, &bytes)?,
                });
            }
            restore::apply_index(&root, &next, path, base.get(path), None)?;
            if path != p {
                let old = capture::disk(&root, path)?;
                originals.insert(path.clone(), old.clone());
                m.working_entries.push(ShelfLayerEntry {
                    path: path.clone(),
                    entry: store_disk(staging.path(), &old.0, &old.1)?,
                });
                updates.insert(path.clone(), tree_bytes(&root, base.get(path), None)?);
            }
        }
    }
    ownership::snapshot(&repo, &root, &mut m, selection)?;
    let saved_paths = manifest_paths(&m);
    filter_manifest(&mut m, &saved_paths);
    for e in m
        .staged_entries
        .iter()
        .chain(&m.working_entries)
        .chain(&m.untracked_entries)
    {
        blob(staging.path(), &e.entry)?;
    }
    for (p, before) in &originals {
        if &capture::disk(&root, p)? != before {
            return Err(invalid("source changed during capture"));
        }
    }
    if head(&root)? != m.base_oid {
        return Err(invalid("HEAD changed during capture"));
    }
    save(
        &staging.path().join("manifest.json"),
        &serde_json::to_vec(&m).map_err(invalid)?,
    )?;
    sync_dir(&staging.path().join("blobs"))?;
    sync_dir(staging.path())?;
    fs::rename(staging.path(), store.shelves_dir().join(&shelf_id))
        .map_err(|e| WtError::io(staging.path(), e))?;
    if let Err(e) = sync_dir(&store.shelves_dir()) {
        // Publication may have reached disk: leave its recovery pin reachable.
        std::mem::forget(pin);
        return Err(capture::recovery(&shelf_id, e));
    }
    pin.disarm();
    if !opts.keep_local {
        (|| {
            if head(&root)? != m.base_oid {
                return Err(invalid("HEAD changed before clearing"));
            }
            crate::local_history::hooks::before_paths_mutation(
                &repo.git_common_dir,
                &root,
                &crate::WtEnv::empty(),
                &updates
                    .keys()
                    .map(std::path::PathBuf::from)
                    .collect::<Vec<_>>(),
                Some(&shelf_id),
                crate::local_history::HistoryReason::BeforeShelve,
                Some("shelve selected"),
            );
            for (p, before) in &originals {
                if &capture::disk(&root, p)? != before {
                    return Err(invalid("source changed before clearing"));
                }
            }
            for (p, (e, b)) in &updates {
                atomic_selected_file(&root, p, e, b)?;
            }
            lock.commit_from_temp_index(&next)?;
            ownership::refresh(&repo, &root, &m, false, None)
        })()
        .map_err(|e| capture::recovery(&shelf_id, e))?;
    }
    report.shelf_id = Some(shelf_id);
    Ok(report)
}

/// Merge only selected payloads, preserving unrelated staged and working changes.
/// ```
/// let _ = vibe_wt::shelf::unshelve_selected;
/// ```
pub fn unshelve_selected(
    worktree_root: &Path,
    shelf_id: &str,
    opts: &UnshelveSelectedOptions,
) -> WtResult<ShelfRestoreOutcome> {
    unshelve_selected_with_options(
        worktree_root,
        shelf_id,
        &ShelfRestoreOptions {
            selected: opts.clone(),
            target_changelist: None,
        },
    )
}
/// Restore with an optional destination list name, ID, or default alias.
pub fn unshelve_selected_with_options(
    worktree_root: &Path,
    shelf_id: &str,
    options: &ShelfRestoreOptions,
) -> WtResult<ShelfRestoreOutcome> {
    let opts = &options.selected;
    if options
        .target_changelist
        .as_ref()
        .is_some_and(|s| s.trim().is_empty())
    {
        return Err(invalid("empty target changelist"));
    }
    let (repo, root, store, initial) = without_preview_writes(|| {
        id(shelf_id)?;
        let (repo, root) = selected_context(worktree_root)?;
        let store = ShelfStore::new(&repo.git_common_dir);
        let m = store.read_manifest(shelf_id)?;
        Ok((repo, root, store, m))
    })?;
    let all = manifest_paths(&initial);
    let paths: BTreeSet<String> = opts
        .paths
        .as_ref()
        .map(|p| p.iter().cloned().collect())
        .unwrap_or_else(|| all.clone());
    if paths.is_empty() || !paths.is_subset(&all) {
        return Err(invalid("empty or unknown unshelve selection"));
    }
    if opts.dry_run {
        return without_preview_writes(|| {
            partial::check_busy(&root)?;
            ensure_unleased_strict_readonly(&repo.git_common_dir, &root, "retry unshelve")?;
            let mut selected = initial;
            filter_manifest(&mut selected, &paths);
            restore_selected(&repo, &root, &store, selected, None, options)
        });
    }
    partial::check_busy(&root)?;
    let _lease = acquire_mutation_lease_guard(&repo.git_common_dir, &root, "retry unshelve")?;
    let _shelves = store.acquire_shelves_lock()?;
    let lock = partial::lock(&root)?;
    let mut m = store.read_manifest(shelf_id)?;
    if serde_json::to_vec(&m).map_err(invalid)? != serde_json::to_vec(&initial).map_err(invalid)? {
        return Err(invalid("shelf changed before restore"));
    }
    filter_manifest(&mut m, &paths);
    restore_selected(&repo, &root, &store, m, Some(lock), options)
}
fn restore_selected(
    repo: &RepoContext,
    root: &Path,
    store: &ShelfStore,
    m: ShelfManifest,
    lock: Option<RealIndexLock>,
    options: &ShelfRestoreOptions,
) -> WtResult<ShelfRestoreOutcome> {
    let opts = &options.selected;
    no_unmerged(root)?;
    let paths = manifest_paths(&m);
    let tmp = tempfile::tempdir().map_err(|e| WtError::io(root, e))?;
    let next = tmp.path().join("index");
    restore::copy_index(root, &next)?;
    let objects = tmp.path().join("objects");
    directory(&objects)?;
    let alternate = repo.git_common_dir.join("objects");
    let iso = Some((objects.as_path(), alternate.as_path()));
    let dir = store.shelves_dir().join(&m.shelf_id);
    let dest_head = head(root)?;
    let dest = capture::index_tree(root, &next)?;
    let planning_index = tmp.path().join("planning-index");
    checked(root, Some(&planning_index), iso, &["read-tree", "--empty"])?;
    for (p, item) in &dest {
        restore::apply_index(root, &planning_index, p, Some(item), iso)?;
    }
    let dest_stage = line(&checked(root, Some(&planning_index), iso, &["write-tree"])?)?;
    let stage = restore::layer_tree(
        root,
        &m.base_oid,
        &m.staged_entries,
        &dir,
        &tmp.path().join("saved-stage"),
        iso,
    )?;
    let work = restore::layer_tree(
        root,
        &stage,
        &m.working_entries,
        &dir,
        &tmp.path().join("saved-work"),
        iso,
    )?;
    let payloads = tmp.path().join("working");
    directory(&payloads)?;
    directory(&payloads.join("blobs"))?;
    let mut current = vec![];
    let mut original = BTreeMap::new();
    for p in paths
        .iter()
        .filter(|p| !m.untracked_entries.iter().any(|e| &e.path == *p))
    {
        let (e, b) = capture::disk(root, p)?;
        current.push(ShelfLayerEntry {
            path: p.clone(),
            entry: store_disk(&payloads, &e, &b)?,
        });
        original.insert(p.clone(), (e, b));
    }
    let onto = restore::layer_tree(
        root,
        &dest_head,
        &current,
        &payloads,
        &tmp.path().join("current"),
        iso,
    )?;
    let mut conflicts = vec![];
    let (stage_base, stage) =
        partial::merge_inputs(root, &m, &dir, tmp.path(), iso, &dest, &stage, true)?;
    let (work_base, work) = partial::merge_inputs(
        root,
        &m,
        &dir,
        tmp.path(),
        iso,
        &tree(root, &onto, iso)?,
        &work,
        false,
    )?;
    let merged_stage = restore::merge(
        root,
        &stage_base,
        &dest_stage,
        &stage,
        iso,
        ShelfConflictKind::StagedMergeConflict,
        &mut conflicts,
    )?;
    let merged_work = restore::merge(
        root,
        &work_base,
        &onto,
        &work,
        iso,
        ShelfConflictKind::WorkingApplyConflict,
        &mut conflicts,
    )?;
    let staged = tree(root, merged_stage.as_deref().unwrap_or(&dest_stage), iso)?;
    let working = tree(root, merged_work.as_deref().unwrap_or(&onto), iso)?;
    conflicts.extend(restore::collisions(
        root,
        &next,
        &dest,
        &staged,
        &working,
        &paths,
        &m.untracked_entries,
    )?);
    if !conflicts.is_empty() {
        return Ok(ShelfRestoreOutcome::Conflicted { conflicts });
    }
    let Some(lock) = lock else {
        return Ok(ShelfRestoreOutcome::Applied {
            restored_paths: paths.len(),
        });
    };
    ChangelistStore::new(&repo.git_common_dir).checkout_place(
        &selected_place(repo, root)?,
        root,
        false,
    )?;
    let applied = (|| {
        crate::local_history::hooks::before_paths_mutation(
            &repo.git_common_dir,
            root,
            &crate::WtEnv::empty(),
            &paths
                .iter()
                .map(std::path::PathBuf::from)
                .collect::<Vec<_>>(),
            Some(&m.shelf_id),
            crate::local_history::HistoryReason::BeforeRestore,
            Some("unshelve selected"),
        );
        for (p, before) in &original {
            if &capture::disk(root, p)? != before {
                return Err(invalid("destination changed during preflight"));
            }
        }
        for p in &paths {
            if m.untracked_entries.iter().any(|e| &e.path == p) {
                continue;
            }
            if staged.get(p) != dest.get(p) {
                if let Some((_, oid)) = staged.get(p) {
                    let b = checked(root, None, iso, &["cat-file", "blob", oid])?;
                    let file = tmp.path().join("import");
                    fs::write(&file, b).map_err(|e| WtError::io(&file, e))?;
                    checked(
                        root,
                        None,
                        None,
                        &[
                            "hash-object",
                            "-w",
                            "--no-filters",
                            file.to_str().ok_or_else(|| invalid("temporary path"))?,
                        ],
                    )?;
                }
                restore::apply_index(root, &next, p, staged.get(p), None)?;
            }
            let (e, b) = tree_bytes(root, working.get(p), iso)?;
            atomic_selected_file(root, p, &e, &b)?;
        }
        for e in &m.untracked_entries {
            atomic_selected_file(root, &e.path, &e.entry, &blob(&dir, &e.entry)?)?;
        }
        lock.commit_from_temp_index(&next)?;
        ownership::refresh(repo, root, &m, true, options.target_changelist.as_deref())?;
        if !opts.keep_shelf {
            let mut residual = store.read_manifest(&m.shelf_id)?;
            let rest = manifest_paths(&residual)
                .difference(&paths)
                .cloned()
                .collect();
            filter_manifest(&mut residual, &rest);
            if manifest_paths(&residual).is_empty() {
                store.drop_shelf_locked(repo, &m.shelf_id)?;
            } else {
                save_residual(store, &residual)?;
            }
        }
        Ok(ShelfRestoreOutcome::Applied {
            restored_paths: paths.len(),
        })
    })();
    applied.map_err(|e| capture::recovery(&m.shelf_id, e))
}

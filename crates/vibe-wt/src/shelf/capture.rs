#![deny(unsafe_code)]
//! Capture separate layers, verify before publication, and clear under the index lease.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
use super::*;
use index_lock::{RealIndexLock, index_path};
use std::collections::BTreeSet;
pub(super) type Snapshot = BTreeMap<String, (String, ShelfEntryKind)>;

pub(super) fn disk(root: &Path, path: &str) -> WtResult<(ShelfEntryKind, Vec<u8>)> {
    parents(root, path)?;
    let p = root.join(path);
    let Some(m) = meta(&p)? else {
        return Ok((ShelfEntryKind::Deleted, vec![]));
    };
    if m.file_type().is_symlink() {
        let target = fs::read_link(&p).map_err(|e| WtError::io(&p, e))?;
        let bytes = target
            .to_str()
            .ok_or_else(|| invalid("non-UTF-8 symlink"))?
            .as_bytes()
            .to_vec();
        return Ok((entry("120000", &bytes)?, bytes));
    }
    if !m.is_file() || vibe_reflink::is_symlink_or_junction(&m) {
        return Err(invalid(format!(
            "ignored_obstruction: special file or directory {path}"
        )));
    }
    #[cfg(unix)]
    let executable = {
        use std::os::unix::fs::PermissionsExt;
        m.permissions().mode() & 0o111 != 0
    };
    #[cfg(not(unix))]
    let executable = false;
    let bytes = read(&p)?;
    Ok((
        entry(if executable { "100755" } else { "100644" }, &bytes)?,
        bytes,
    ))
}
pub(super) fn snapshot(root: &Path, index: &Path) -> WtResult<Snapshot> {
    let raw = checked(
        root,
        Some(index),
        None,
        &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
    )?;
    let mut snap = Snapshot::new();
    for r in raw.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        let s = text(r)?;
        let path = s.get(3..).ok_or_else(|| invalid("invalid status record"))?;
        if path == ".env.vwt" {
            continue;
        }
        snap.insert(path.into(), (s[..2].into(), disk(root, path)?.0));
    }
    Ok(snap)
}
pub(super) fn index_tree(root: &Path, index: &Path) -> WtResult<Tree> {
    if !line(&checked(
        root,
        Some(index),
        None,
        &["rev-parse", "--shared-index-path"],
    )?)?
    .is_empty()
    {
        return Err(invalid("split index unsupported"));
    }
    if !checked(root, Some(index), None, &["ls-files", "--unmerged", "-z"])?.is_empty() {
        return Err(invalid("unmerged index unsupported"));
    }
    let flags = checked(root, Some(index), None, &["ls-files", "-v", "-z"])?;
    if flags
        .split(|b| *b == 0)
        .filter(|s| !s.is_empty())
        .any(|s| !s.starts_with(b"H "))
    {
        return Err(invalid("skip-worktree or assume-unchanged unsupported"));
    }
    let raw = checked(root, Some(index), None, &["ls-files", "--stage", "-z"])?;
    let mut out = Tree::new();
    for r in raw.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        let (m, p) = text(r)?
            .split_once('\t')
            .ok_or_else(|| invalid("invalid index"))?;
        if p == ".env.vwt" {
            continue;
        }
        relative(p)?;
        let fields: Vec<_> = m.split(' ').collect();
        if fields.len() != 3 || fields[2] != "0" {
            return Err(invalid("invalid index stage"));
        }
        out.insert(p.into(), (fields[0].into(), fields[1].into()));
    }
    Ok(out)
}
fn special_files(root: &Path, index: &Path, tracked: &Tree) -> WtResult<()> {
    let mut dirs = vec![String::new()];
    while let Some(dir) = dirs.pop() {
        for ent in fs::read_dir(root.join(&dir)).map_err(|e| WtError::io(root, e))? {
            let ent = ent.map_err(|e| WtError::io(root, e))?;
            let name = ent
                .file_name()
                .into_string()
                .map_err(|_| invalid("non-UTF-8 path"))?;
            if name == ".git" || name == ".env.vwt" {
                continue;
            }
            let p = if dir.is_empty() {
                name
            } else {
                format!("{dir}/{name}")
            };
            if tracked.get(&p).is_some_and(|(m, _)| m == "160000") {
                continue;
            }
            let m = fs::symlink_metadata(ent.path()).map_err(|e| WtError::io(ent.path(), e))?;
            if m.is_file() || m.file_type().is_symlink() {
                continue;
            }
            let out = git(root, Some(index), None, &["check-ignore", "-q", "--", &p])?;
            match out.status_code {
                Some(0) => continue,
                Some(1) => (),
                _ => return Err(invalid("cannot inspect ignores")),
            }
            if m.is_dir() && !vibe_reflink::is_symlink_or_junction(&m) {
                dirs.push(p);
            } else {
                return Err(invalid("special worktree entry"));
            }
        }
    }
    Ok(())
}
pub(super) fn write_disk(
    root: &Path,
    path: &str,
    e: &ShelfEntryKind,
    bytes: &[u8],
) -> WtResult<()> {
    parents(root, path)?;
    let p = root.join(path);
    if let Some(m) = meta(&p)? {
        if m.is_dir() {
            return Err(invalid(format!("directory collision {path}")));
        }
        fs::remove_file(&p).map_err(|e| WtError::io(&p, e))?;
    }
    if matches!(e, ShelfEntryKind::Deleted) {
        return Ok(());
    }
    let mut parent = root.to_owned();
    let mut parts = path.split('/').peekable();
    while let Some(c) = parts.next() {
        if parts.peek().is_some() {
            parent.push(c);
            directory(&parent)?;
        }
    }
    match e {
        ShelfEntryKind::RegularFile { executable, .. } => {
            save(&p, bytes)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(
                    &p,
                    fs::Permissions::from_mode(if *executable { 0o755 } else { 0o644 }),
                )
                .map_err(|e| WtError::io(&p, e))?;
            }
            #[cfg(not(unix))]
            let _ = executable;
        }
        ShelfEntryKind::Symlink { target, .. } => {
            #[cfg(unix)]
            std::os::unix::fs::symlink(target, &p).map_err(|e| WtError::io(&p, e))?;
            #[cfg(windows)]
            std::os::windows::fs::symlink_file(target, &p).map_err(|e| WtError::io(&p, e))?;
        }
        ShelfEntryKind::Deleted => (),
    }
    Ok(())
}
pub(super) fn delta(a: &Tree, b: &Tree) -> BTreeSet<String> {
    a.keys()
        .chain(b.keys())
        .filter(|p| a.get(*p) != b.get(*p))
        .cloned()
        .collect()
}
pub(super) fn write_tree_path(
    root: &Path,
    p: &str,
    item: Option<&(String, String)>,
    iso: Option<(&Path, &Path)>,
) -> WtResult<()> {
    if let Some((mode, oid)) = item {
        let b = checked(root, None, iso, &["cat-file", "blob", oid])?;
        write_disk(root, p, &entry(mode, &b)?, &b)
    } else {
        write_disk(root, p, &ShelfEntryKind::Deleted, &[])
    }
}
fn obstructions(
    root: &Path,
    paths: &BTreeSet<String>,
    base: &Tree,
    snap: &Snapshot,
) -> WtResult<()> {
    for p in paths {
        if base.contains_key(p) {
            parents(root, p).map_err(|e| invalid(format!("ignored_obstruction: {e}")))?;
            if let Some(m) = meta(&root.join(p))? {
                if m.is_dir() || !snap.contains_key(p) {
                    return Err(invalid(format!("ignored_obstruction: {p}")));
                }
            }
        }
    }
    Ok(())
}
pub(super) fn recovery(id: &str, err: WtError) -> WtError {
    invalid(format!(
        "restore failed while applying shelf {id}: {err}; shelf {id} is retained — clean the worktree (e.g. git reset --hard HEAD and remove partial untracked files) before retrying"
    ))
}
impl ShelfStore {
    /// Capture staged, working and untracked layers without adding Git objects.
    /// ```
    /// let _ = vibe_wt::shelf::ShelfStore::shelve_worktree;
    /// ```
    pub fn shelve_worktree(
        &self,
        repo: &RepoContext,
        worktree: &Path,
        branch: &str,
        place_id: Option<&str>,
        clear_after: bool,
    ) -> WtResult<Option<ShelfManifest>> {
        self.shelve_worktree_with_hooks(
            repo,
            worktree,
            branch,
            place_id,
            clear_after,
            ShelfCaptureHooks::default(),
        )
    }
    /// Capture with probes at the two bounded verification boundaries.
    /// ```
    /// let _ = vibe_wt::shelf::ShelfStore::shelve_worktree_with_hooks;
    /// ```
    pub fn shelve_worktree_with_hooks(
        &self,
        repo: &RepoContext,
        worktree: &Path,
        branch: &str,
        place_id: Option<&str>,
        clear_after: bool,
        hooks: ShelfCaptureHooks<'_>,
    ) -> WtResult<Option<ShelfManifest>> {
        let _lease = self.acquire_shelves_lock()?;
        self.shelve_worktree_locked(
            &_lease,
            repo,
            worktree,
            branch,
            place_id,
            clear_after,
            None,
            hooks,
        )
    }
    pub(super) fn shelve_worktree_locked(
        &self,
        _lease: &ShelvesLock,
        repo: &RepoContext,
        worktree: &Path,
        branch: &str,
        place_id: Option<&str>,
        clear_after: bool,
        explicit_shelf_id: Option<&str>,
        hooks: ShelfCaptureHooks<'_>,
    ) -> WtResult<Option<ShelfManifest>> {
        if repo.git_common_dir != self.common_dir {
            return Err(invalid("different repository"));
        }
        let base_oid = head(worktree)?;
        let real = index_path(worktree)?;
        let original = if check(&real, false)? {
            read(&real)?
        } else {
            vec![]
        };
        let index_sha256 = digest(&original);
        let tmp = tempfile::tempdir().map_err(|e| WtError::io(&real, e))?;
        let snap_index = tmp.path().join("snap_index");
        if !original.is_empty() {
            save(&snap_index, &original)?;
        }
        let tracked = index_tree(worktree, &snap_index)?;
        special_files(worktree, &snap_index, &tracked)?;
        let base = tree(worktree, &base_oid, None)?;
        let snap = snapshot(worktree, &snap_index)?;
        let staged = delta(&base, &tracked);
        let shelf_id = explicit_shelf_id
            .map(str::to_owned)
            .unwrap_or_else(|| format!("shelf-{}", crate::ops_journal::next_op_id()));
        let staging = self.shelves_dir().join(format!(".staging-{shelf_id}"));
        directory(&staging)?;
        directory(&staging.join("blobs"))?;
        let changelist_store = crate::git_client::ChangelistStore::new(&self.common_dir);
        let (cl_rev, cl_snap) = match place_id {
            Some(id) => changelist_store.snapshot_place_with_rev(id)?,
            None => (0, None),
        };
        let result = (|| {
            let mut m = ShelfManifest {
                partial_layers: BTreeMap::new(),
                partial_hunk_notes: BTreeMap::new(),
                title: None,
                changelists: cl_snap.clone(),
                schema: 1,
                shelf_id: shelf_id.clone(),
                branch: branch.into(),
                place_id: place_id.map(Into::into),
                base_oid: base_oid.clone(),
                created_at_ms: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as u64,
                staged_entries: vec![],
                working_entries: vec![],
                untracked_entries: vec![],
            };
            for p in &staged {
                if p == ".env.vwt" {
                    continue;
                }
                if base.get(p).is_some_and(|(mode, _)| mode == "160000") {
                    return Err(invalid("changed gitlink"));
                }
                let e = if let Some((mode, oid)) = tracked.get(p) {
                    put(
                        &staging,
                        mode,
                        &checked(worktree, None, None, &["cat-file", "blob", oid])?,
                    )?
                } else {
                    ShelfEntryKind::Deleted
                };
                m.staged_entries.push(ShelfLayerEntry {
                    path: p.clone(),
                    entry: e,
                });
            }
            for (p, (xy, e)) in &snap {
                if xy == "??" || xy.as_bytes()[1] != b' ' {
                    if tracked.get(p).is_some_and(|(m, _)| m == "160000") {
                        return Err(invalid("changed gitlink"));
                    }
                    let (now, bytes) = disk(worktree, p)?;
                    if &now != e {
                        return Err(invalid("source_changed: during capture"));
                    }
                    if let Some(h) = hash(e) {
                        let dest = staging.join("blobs").join(h);
                        if !check(&dest, false)? {
                            save(&dest, &bytes)?;
                        }
                    }
                    let layer = if xy == "??" {
                        &mut m.untracked_entries
                    } else {
                        &mut m.working_entries
                    };
                    layer.push(ShelfLayerEntry {
                        path: p.clone(),
                        entry: e.clone(),
                    });
                }
            }
            if m.staged_entries.is_empty()
                && m.working_entries.is_empty()
                && m.untracked_entries.is_empty()
            {
                if explicit_shelf_id.is_some() {
                    clear_matching_orphan_pin(
                        &self.common_dir,
                        &self.shelves_dir(),
                        &shelf_id,
                        &base_oid,
                    )?;
                }
                return Ok(None);
            }
            let clear_plan: BTreeSet<_> = m
                .staged_entries
                .iter()
                .chain(&m.working_entries)
                .map(|e| e.path.clone())
                .collect();
            let clean = tmp.path().join("clean_base_index");
            if clear_after {
                checked(worktree, Some(&clean), None, &["read-tree", &base_oid])?;
                obstructions(worktree, &clear_plan, &base, &snap)?;
            }
            let lock = if clear_after {
                Some(RealIndexLock::acquire(worktree)?)
            } else {
                None
            };
            if let Some(h) = hooks.before_verify {
                h();
            }
            let recheck = tmp.path().join("recheck_index");
            if !original.is_empty() {
                save(&recheck, &original)?;
            }
            let real_hash = || -> WtResult<String> {
                Ok(digest(&if check(&real, false)? {
                    read(&real)?
                } else {
                    vec![]
                }))
            };
            if head(worktree)? != base_oid
                || real_hash()? != index_sha256
                || snapshot(worktree, &recheck)
                    .map_err(|e| invalid(format!("source_changed: {e}")))?
                    != snap
            {
                return Err(invalid("source_changed: snapshot verification"));
            }
            if clear_after {
                obstructions(worktree, &clear_plan, &base, &snap)
                    .map_err(|e| invalid(format!("source_changed: {e}")))?;
            }
            save(
                &staging.join("manifest.json"),
                &serde_json::to_vec(&m).map_err(invalid)?,
            )?;
            sync_dir(&staging.join("blobs"))?;
            sync_dir(&staging)?;
            let mut pin = if explicit_shelf_id.is_some() {
                create_or_adopt_matching_gc_pin(
                    &self.common_dir,
                    &self.shelves_dir(),
                    &shelf_id,
                    &base_oid,
                )?
            } else {
                create_owned_gc_pin(&self.common_dir, &shelf_id, &base_oid)?
            };
            fs::rename(&staging, self.shelves_dir().join(&shelf_id))
                .map_err(|e| WtError::io(&staging, e))?;
            sync_dir(&self.shelves_dir())?;
            pin.disarm();
            if let Some(lock) = lock {
                if let Some(h) = hooks.after_verify_before_clear {
                    h();
                }
                let verify = || -> WtResult<()> {
                    if real_hash()? != index_sha256 {
                        return Err(invalid("index drift"));
                    }
                    for (p, (_, e)) in &snap {
                        if &disk(worktree, p)?.0 != e {
                            return Err(invalid(format!("file drift {p}")));
                        }
                    }
                    obstructions(worktree, &clear_plan, &base, &snap)
                };
                crate::local_history::hooks::before_worktree_mutation(
                    &self.common_dir,
                    worktree,
                    &crate::WtEnv::empty(),
                    Some(&shelf_id),
                    crate::local_history::HistoryReason::BeforeShelve,
                    Some("shelve"),
                );
                verify().map_err(|e| {
                    recovery(
                        &shelf_id,
                        invalid(format!("concurrent_drift_during_clear: {e}")),
                    )
                })?;
                let clear = (|| {
                    for p in &clear_plan {
                        write_tree_path(worktree, p, base.get(p), None)?;
                    }
                    for e in &m.untracked_entries {
                        if !base.contains_key(&e.path) {
                            write_disk(worktree, &e.path, &ShelfEntryKind::Deleted, &[])?;
                        }
                    }
                    checked(
                        worktree,
                        Some(&clean),
                        None,
                        &["update-index", "-q", "--refresh"],
                    )?;
                    lock.commit_from_temp_index(&clean)
                })();
                clear.map_err(|e| recovery(&shelf_id, e))?;
                if let (Some(id), Some(_)) = (place_id, cl_snap.as_ref()) {
                    changelist_store.clear_place_checked(id, Some(cl_rev), cl_snap.as_ref())?;
                }
            }
            Ok(Some(m))
        })();
        if staging.exists() {
            crate::ops_trash::remove_tree_nofollow(&staging)?;
        }
        result
    }
}

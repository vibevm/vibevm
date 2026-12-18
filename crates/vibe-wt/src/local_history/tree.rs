use super::*;
use std::collections::BTreeSet;

// On Linux pin each directory while visiting its children, including the
// destination of a restore. A concurrent symlink swap cannot redirect a read.
struct Directory {
    path: PathBuf,
    #[cfg(target_os = "linux")]
    _handle: File,
}
impl Directory {
    fn open(path: &Path) -> WtResult<Self> {
        #[cfg(target_os = "linux")]
        {
            use std::os::{fd::AsRawFd, unix::fs::OpenOptionsExt};
            let f = OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY)
                .open(path)
                .map_err(|e| WtError::io(path, e))?;
            Ok(Self {
                path: format!("/proc/self/fd/{}", f.as_raw_fd()).into(),
                _handle: f,
            })
        }
        #[cfg(not(target_os = "linux"))]
        {
            if !fs::symlink_metadata(path)
                .map_err(|e| WtError::io(path, e))?
                .is_dir()
            {
                return Err(invalid("expected directory"));
            }
            Ok(Self { path: path.into() })
        }
    }
    fn parents(root: &Path, rel: &Path, create: bool) -> WtResult<Option<Self>> {
        let mut dir = Self::open(root)?;
        for part in rel.parent().ok_or_else(|| invalid("missing parent"))? {
            let child = dir.path.join(part);
            match fs::symlink_metadata(&child) {
                Ok(m) if m.is_symlink() => return Ok(None),
                Ok(_) => (),
                Err(e) if create && e.kind() == io::ErrorKind::NotFound => {
                    fs::create_dir(&child).map_err(|e| WtError::io(&child, e))?
                }
                Err(e) => return Err(WtError::io(&child, e)),
            }
            dir = Self::open(&child)?;
        }
        Ok(Some(dir))
    }
}
fn read_limited(path: &Path, limit: u64) -> WtResult<Vec<u8>> {
    let mut bytes = vec![];
    schema::regular(path, OpenOptions::new().read(true))?
        .take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|e| WtError::io(path, e))?;
    Ok(bytes)
}
impl LocalHistoryStore {
    pub fn capture_before_delete_tree(
        &self,
        root: &Path,
        key: &str,
        targets: &[PathBuf],
        op: &str,
        ignored: &dyn Fn(&Path) -> bool,
    ) -> WtResult<CaptureReport> {
        let mut report = CaptureReport {
            op_id: op.into(),
            ..Default::default()
        };
        if !self.prefs.enabled {
            return Ok(report);
        }
        if fs::metadata(&self.root)
            .map_err(|e| WtError::io(&self.root, e))?
            .permissions()
            .readonly()
        {
            return Err(invalid("read-only history store"));
        }
        let mut pending = targets.to_vec();
        let mut seen = BTreeSet::new();
        let mut files = vec![];
        let limit = self.prefs.max_delete_binary_bytes;
        while let Some(rel) = pending.pop() {
            if is_secret_path(&rel) {
                report.excluded_secrets += 1;
                continue;
            }
            if !seen.insert(rel.clone()) {
                continue;
            }
            if !self.prefs.include_gitignored && ignored(&rel) {
                report.excluded_gitignored += 1;
                continue;
            }
            let Some(parent) = Directory::parents(root, &rel, false)? else {
                report.skipped_symlinks += 1;
                continue;
            };
            let path = parent.path.join(rel.file_name().unwrap());
            let meta = fs::symlink_metadata(&path).map_err(|e| WtError::io(&path, e))?;
            if meta.is_symlink() {
                report.skipped_symlinks += 1;
                continue;
            }
            if meta.is_dir() {
                let dir = Directory::open(&path)?;
                for entry in fs::read_dir(&dir.path).map_err(|e| WtError::io(&path, e))? {
                    pending.push(rel.join(entry.map_err(|e| WtError::io(&path, e))?.file_name()))
                }
            } else if !meta.is_file() {
                return Err(invalid("not a regular file"));
            } else if meta.len() > limit {
                report.excluded_too_large += 1
            } else {
                files.push(rel)
            }
        }
        if files.is_empty() {
            return Ok(report);
        }
        let (_guard, mut db) = self.db()?;
        let tx = db.transaction().wt()?;
        let mut batch = blobs::Batch::default();
        for rel in files {
            let parent = Directory::parents(root, &rel, false)?
                .ok_or_else(|| invalid("directory replaced by symlink"))?;
            let path = parent.path.join(rel.file_name().unwrap());
            let bytes = read_limited(&path, limit)?;
            if bytes.len() as u64 > limit {
                report.excluded_too_large += 1;
                continue;
            }
            self.insert(
                &tx,
                &mut batch,
                RecordRequest {
                    worktree_key: key,
                    rel_path: &rel,
                    bytes: &bytes,
                    reason: HistoryReason::BeforeDelete,
                    label: None,
                    op_id: Some(op),
                    is_delete: true,
                },
            )?;
            report.saved_files += 1;
            report.saved_bytes += bytes.len() as u64;
        }
        batch.finish(&self.blobs())?;
        tx.commit().wt()?;
        Ok(report)
    }
    pub fn restore_revision(
        &self,
        root: &Path,
        key: &str,
        rel: &Path,
        spec: impl ToString,
        op: &str,
    ) -> WtResult<RestoreReport> {
        if is_secret_path(rel) {
            return Err(invalid("excluded restore destination"));
        }
        let (entry, bytes) = self.show_revision(key, rel, spec)?;
        let parent = Directory::parents(root, rel, true)?
            .ok_or_else(|| invalid("symlink in restore path"))?;
        let path = parent.path.join(rel.file_name().unwrap());
        let saved_id = match fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_file() => {
                let limit = self.prefs.max_delete_binary_bytes;
                let current = read_limited(&path, limit)?;
                if current.len() as u64 > limit {
                    return Err(invalid("current file too large for reversible restore"));
                }
                // This is a destructive replacement, not a save. Allow a binary backup,
                // but don't mark it as a deletion in the user's timeline.
                let (_guard, mut db) = self.db()?;
                let tx = db.transaction().wt()?;
                let mut batch = blobs::Batch::default();
                let result = self.insert(
                    &tx,
                    &mut batch,
                    RecordRequest {
                        worktree_key: key,
                        rel_path: rel,
                        bytes: &current,
                        reason: HistoryReason::BeforeRestore,
                        label: None,
                        op_id: Some(op),
                        is_delete: false,
                    },
                )?;
                batch.finish(&self.blobs())?;
                tx.commit().wt()?;
                let CaptureOutcome::Saved(id) = result else {
                    return Err(invalid("failed to snapshot existing file"));
                };
                Some(id)
            }
            Ok(_) => return Err(invalid("refusing non-regular restore target")),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(WtError::io(&path, e)),
        };
        blobs::atomic(&path, &bytes)?;
        Ok(RestoreReport {
            restored_id: entry.id,
            saved_id,
            restored_bytes: bytes.len() as u64,
        })
    }
}

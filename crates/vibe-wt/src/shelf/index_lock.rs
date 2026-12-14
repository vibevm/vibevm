//! Git-compatible continuous index lease with independent cleanup ownership.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
use super::*;
use std::{fs::File, io::Write};
pub(super) struct RealIndexLock {
    index_path: PathBuf,
    lock_path: PathBuf,
    file: Option<File>,
    committed: bool,
}
#[derive(Clone, Copy, PartialEq)]
enum FailStage {
    Write,
    Sync,
    Rename,
}
pub(super) fn index_path(worktree: &Path) -> WtResult<PathBuf> {
    Ok(PathBuf::from(line(&checked(
        worktree,
        None,
        None,
        &["rev-parse", "--path-format=absolute", "--git-path", "index"],
    )?)?))
}
impl RealIndexLock {
    pub(super) fn acquire(worktree: &Path) -> WtResult<Self> {
        let index_path = index_path(worktree)?;
        let mut name = index_path.as_os_str().to_os_string();
        name.push(".lock");
        let lock_path = PathBuf::from(name);
        let f = options()
            .write(true)
            .create_new(true)
            .open(&lock_path)
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::AlreadyExists {
                    WtError::SafetyGate { gate: "git-index-locked".into(), path: lock_path.clone(), reason: format!("Git index lock `{}` exists (another Git process may be running, or a prior process crashed while updating the index); wait for active Git commands to finish, remove stale `{}` if none are running, and re-run to resume recovery", lock_path.display(), lock_path.display()) }
                } else { WtError::io(&lock_path, e) }
            })?;
        Ok(Self {
            index_path,
            lock_path,
            file: Some(f),
            committed: false,
        })
    }
    pub(super) fn commit_from_temp_index(self, prepared_temp_index: &Path) -> WtResult<()> {
        self.commit_with_failpoint(prepared_temp_index, None)
    }
    fn commit_with_failpoint(mut self, temp: &Path, failpoint: Option<FailStage>) -> WtResult<()> {
        let bytes = read(temp)?;
        let fail = |stage| {
            if failpoint == Some(stage) {
                Err(invalid("injected index installation failure"))
            } else {
                Ok(())
            }
        };
        fail(FailStage::Write)?;
        self.file
            .as_mut()
            .ok_or_else(|| invalid("missing index lock handle"))?
            .write_all(&bytes)
            .map_err(|e| WtError::io(&self.lock_path, e))?;
        fail(FailStage::Sync)?;
        self.file
            .as_ref()
            .ok_or_else(|| invalid("missing index lock handle"))?
            .sync_all()
            .map_err(|e| WtError::io(&self.lock_path, e))?;
        drop(self.file.take());
        fail(FailStage::Rename)?;
        fs::rename(&self.lock_path, &self.index_path)
            .map_err(|e| WtError::io(&self.index_path, e))?;
        self.committed = true;
        Ok(())
    }
}
impl Drop for RealIndexLock {
    fn drop(&mut self) {
        drop(self.file.take());
        if !self.committed {
            let _ = fs::remove_file(&self.lock_path);
        }
    }
}
#[test]
fn p1a_unit_real_index_lock_cleans_up_on_write_sync_and_rename_failures() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    checked(root, None, None, &["init", "-qb", "main"]).unwrap();
    fs::write(root.join("a"), b"a").unwrap();
    checked(root, None, None, &["add", "a"]).unwrap();
    let index = root.join(".git/index");
    let original = read(&index).unwrap();
    let prepared = root.join("prepared");
    fs::write(&prepared, &original).unwrap();
    for stage in [FailStage::Write, FailStage::Sync, FailStage::Rename] {
        let lock = RealIndexLock::acquire(root).unwrap();
        assert!(lock.commit_with_failpoint(&prepared, Some(stage)).is_err());
        assert_eq!(read(&index).unwrap(), original);
        assert!(!root.join(".git/index.lock").exists());
        checked(root, None, None, &["add", "a"]).unwrap();
    }
}

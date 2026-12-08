//! Same-directory durable replacement and repository-scoped mutation lease.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use crate::{
    error::{WtError, WtResult},
    lock_guard::refused,
};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::Path,
};
pub(crate) fn dir(path: &Path) -> WtResult<()> {
    match fs::create_dir(path) {
        Ok(()) => {
            if let Some(p) = path.parent() {
                sync_dir(p)?;
            }
        }
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(WtError::io(path, e)),
    };
    let m = fs::symlink_metadata(path).map_err(|e| WtError::io(path, e))?;
    if !m.is_dir() || vibe_reflink::is_symlink_or_junction(&m) {
        return Err(refused(path, "expected an ordinary, owned directory"));
    }
    Ok(())
}
pub(crate) fn sync_dir(p: &Path) -> WtResult<()> {
    #[cfg(unix)]
    File::open(p)
        .and_then(|f| f.sync_all())
        .map_err(|e| WtError::io(p, e))?;
    #[cfg(not(unix))]
    let _ = p;
    Ok(())
}
pub(crate) fn lease(common: &Path) -> WtResult<File> {
    let parent = common.join("vwt");
    dir(&parent)?;
    lock(&parent.join("mutation.lock"))
}
pub(crate) fn lock(p: &Path) -> WtResult<File> {
    let f = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(p)
        .map_err(|e| WtError::io(p, e))?;
    f.try_lock().map_err(|e| {
        refused(
            p,
            format!("cannot acquire mutation lease: {e}; retry later"),
        )
    })?;
    Ok(f)
}
pub(crate) fn save(p: &Path, bytes: &[u8]) -> WtResult<()> {
    let parent = p.parent().ok_or_else(|| refused(p, "missing parent"))?;
    let mut f = tempfile::NamedTempFile::new_in(parent).map_err(|e| WtError::io(parent, e))?;
    f.write_all(bytes)
        .and_then(|()| f.as_file().sync_all())
        .map_err(|e| WtError::io(p, e))?;
    f.persist(p).map_err(|e| WtError::io(p, e.error))?;
    sync_dir(parent)
}
pub(crate) fn json(p: &Path, value: &impl serde::Serialize) -> WtResult<()> {
    save(
        p,
        &serde_json::to_vec_pretty(value).map_err(|e| refused(p, e.to_string()))?,
    )
}
pub(crate) fn load<T: serde::de::DeserializeOwned>(p: &Path) -> WtResult<Option<T>> {
    match fs::read(p) {
        Ok(b) => serde_json::from_slice(&b)
            .map(Some)
            .map_err(|e| refused(p, format!("invalid journal: {e}"))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(WtError::io(p, e)),
    }
}

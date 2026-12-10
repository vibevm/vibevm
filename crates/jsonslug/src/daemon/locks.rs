//! Persistent independent launcher and leader locks; platform file handles never inherit.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use crate::{Result, platform};
use std::{
    fs::{File, TryLockError},
    io::ErrorKind,
    path::Path,
};
pub(super) fn attempt(dir: &Path, name: &str) -> Result<Option<File>> {
    let p = dir.join(name);
    let f = match platform::private_file(&p, true) {
        Ok(f) => f,
        Err(e) if e.kind() == ErrorKind::AlreadyExists => platform::private_file(&p, false)?,
        Err(e) => return Err(e.into()),
    };
    match f.try_lock() {
        Ok(()) => Ok(Some(f)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(e.into()),
    }
}

//! Validate every component before SQLite sees the pathname. The store lives in a private directory.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
pub(crate) mod replace;
#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix as os;
#[cfg(windows)]
mod windows;
use crate::{Error, Result};
use std::{
    fs::File,
    io::{self, Read},
    path::{Component, Path},
};
#[cfg(windows)]
use windows as os;
fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "expected an ordinary, private, no-follow path",
    )
}
fn validate(path: &Path) -> io::Result<()> {
    if !path.is_absolute() || path.file_name().is_none() {
        return Err(invalid());
    }
    for part in path.components() {
        match part {
            Component::RootDir => (),
            #[cfg(windows)]
            Component::Prefix(prefix) if matches!(prefix.kind(), std::path::Prefix::Disk(_)) => (),
            Component::Normal(name) => {
                let s = name.to_str().ok_or_else(invalid)?;
                let stem = s.split('.').next().unwrap_or_default().to_ascii_uppercase();
                if s == ":memory:"
                    || s.contains([':', '\0', '\\', '?', '*', '<', '>', '|', '"'])
                    || s.ends_with(['.', ' '])
                    || s.chars().any(char::is_control)
                    || matches!(
                        stem.as_str(),
                        "CON" | "NUL" | "PRN" | "AUX" | "CONIN$" | "CONOUT$"
                    )
                    || ["COM", "LPT"].iter().any(|p| {
                        stem.strip_prefix(p).is_some_and(|n| {
                            matches!(
                                n,
                                "1" | "2"
                                    | "3"
                                    | "4"
                                    | "5"
                                    | "6"
                                    | "7"
                                    | "8"
                                    | "9"
                                    | "¹"
                                    | "²"
                                    | "³"
                            )
                        })
                    })
                {
                    return Err(invalid());
                }
            }
            _ => return Err(invalid()),
        }
    }
    Ok(())
}
fn parents(path: &Path, private: bool) -> io::Result<()> {
    validate(path)?;
    let parent = path.parent().ok_or_else(invalid)?;
    for dir in parent.ancestors().collect::<Vec<_>>().into_iter().rev() {
        if dir.as_os_str().is_empty() {
            continue;
        }
        match os::directory(dir, private && dir == parent) {
            Err(e) if private && e.kind() == io::ErrorKind::NotFound => {
                match os::mkdir(dir) {
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
                    other => other?,
                };
                os::directory(dir, true)?
            }
            other => other?,
        }
    }
    Ok(())
}
fn existing(path: &Path, private: bool) -> io::Result<Option<File>> {
    match os::file(path, private, false) {
        Ok(f) => Ok(Some(f)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
#[cfg(unix)]
pub(crate) fn user_id() -> u32 {
    unix::uid()
}
#[cfg(unix)]
pub(crate) fn safe_unix_mode(m: &std::fs::Metadata) -> bool {
    unix::safe_non_private_mode(m)
}
pub(crate) fn private_parent(path: &Path) -> io::Result<()> {
    parents(path, true)
}
pub(crate) fn private_file(path: &Path, new: bool) -> io::Result<File> {
    parents(path, true)?;
    os::file(path, true, new)
}
pub(crate) fn database(path: &Path) -> Result<()> {
    parents(path, true)?;
    for suffix in ["-wal", "-shm", "-journal"] {
        let mut side = path.as_os_str().to_owned();
        side.push(suffix);
        existing(Path::new(&side), true)?;
    }
    if existing(path, true)?.is_none() {
        match os::file(path, true, true) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                os::file(path, true, false)?;
            }
            other => {
                other?;
            }
        }
    }
    Ok(())
}
/// A read-only SQLite connection may still create a WAL index. When either WAL
/// companion is absent, inspect a disposable copy instead. The live connection
/// independently repeats the identity check before any persistent pragma.
pub(crate) fn inspect<T>(path: &Path, check: impl FnOnce(&Path) -> Result<T>) -> Result<T> {
    let mut header = [0; 20];
    let mut db = os::file(path, true, false)?;
    db.read_exact(&mut header)?;
    if header[18..20] != [2, 2] {
        return check(path);
    }
    let side = |suffix: &str| {
        let mut p = path.as_os_str().to_owned();
        p.push(suffix);
        std::path::PathBuf::from(p)
    };
    let wal = existing(&side("-wal"), true)?;
    if wal.is_some() && existing(&side("-shm"), true)?.is_some() {
        return check(path);
    }
    let nonce = getrandom::u64().map_err(|_| io::Error::other("scratch name unavailable"))?;
    let dir = path
        .parent()
        .ok_or_else(invalid)?
        .join(format!(".jsonslug-inspect-{nonce:016x}"));
    os::mkdir(&dir)?;
    let copy = dir.join("db");
    let result = (|| {
        use std::io::Seek;
        db.rewind()?;
        io::copy(&mut db, &mut os::file(&copy, true, true)?)?;
        if let Some(mut wal) = wal {
            io::copy(&mut wal, &mut os::file(&dir.join("db-wal"), true, true)?)?;
        }
        check(&copy)
    })();
    std::fs::remove_dir_all(&dir)?;
    result
}
pub(crate) fn bounded(path: &Path, limit: u64) -> Result<Vec<u8>> {
    parents(path, false)?;
    let file = os::file(path, false, false)?;
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(Error::Invalid("input exceeds byte limit"));
    }
    Ok(bytes)
}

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
            Component::Prefix(prefix)
                if matches!(
                    prefix.kind(),
                    std::path::Prefix::Disk(_) | std::path::Prefix::VerbatimDisk(_)
                ) =>
            {
                ()
            }
            Component::Normal(name) => {
                let s = name.to_str().ok_or_else(invalid)?;
                let stem = s.split('.').next().unwrap_or_default().to_ascii_uppercase();
                if s == ":memory:"
                    || s.contains(['/', ':', '\0', '\\', '?', '*', '<', '>', '|', '"'])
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
/// Keep SQLite and the component walker on the same local disk spelling.
pub(crate) fn normalized(path: &Path) -> io::Result<&Path> {
    validate(path)?;
    #[cfg(windows)]
    if let Some(Component::Prefix(prefix)) = path.components().next()
        && let std::path::Prefix::VerbatimDisk(_) = prefix.kind()
    {
        let local = path
            .to_str()
            .and_then(|p| p.strip_prefix(r"\\?\"))
            .ok_or_else(invalid)?;
        let local = Path::new(local);
        validate(local)?;
        return Ok(local);
    }
    Ok(path)
}
fn parents(path: &Path, private: bool) -> io::Result<()> {
    walk_parents(path, private, private)
}
fn walk_parents(path: &Path, private: bool, create: bool) -> io::Result<()> {
    validate(path)?;
    let parent = path.parent().ok_or_else(invalid)?;
    for dir in parent.ancestors().collect::<Vec<_>>().into_iter().rev() {
        if dir.as_os_str().is_empty() {
            continue;
        }
        match os::directory(dir, private && dir == parent) {
            Err(e) if create && e.kind() == io::ErrorKind::NotFound => {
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
    sidecars(path)?;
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
pub(crate) fn existing_private_file(path: &Path) -> io::Result<Option<File>> {
    match walk_parents(path, true, false) {
        Ok(()) => existing(path, true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
/// Validate every companion, including a rollback journal. Return whether a WAL companion exists.
pub(crate) fn sidecars(path: &Path) -> io::Result<bool> {
    let mut live = false;
    for suffix in ["-wal", "-shm", "-journal"] {
        let mut side = path.as_os_str().to_owned();
        side.push(suffix);
        if existing(Path::new(&side), true)?.is_some() && suffix != "-journal" {
            live = true;
        }
    }
    Ok(live)
}
pub(crate) fn existing_database(path: &Path) -> Result<bool> {
    match walk_parents(path, true, false) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        other => other?,
    }
    sidecars(path)?;
    Ok(existing(path, true)?.is_some())
}
/// Read the validated SQLite header without asking SQLite to open a WAL index.
pub(crate) fn wal_header(path: &Path) -> io::Result<bool> {
    let mut bytes = [0; 20];
    match os::file(path, true, false)?.read_exact(&mut bytes) {
        Ok(()) => Ok(&bytes[..16] == b"SQLite format 3\0" && bytes[18..20] == [2, 2]),
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => Ok(false),
        Err(e) => Err(e),
    }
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

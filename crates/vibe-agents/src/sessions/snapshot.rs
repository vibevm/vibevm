#![deny(unsafe_code)]
use super::lock::companion;
use rusqlite::{Connection, OpenFlags};
use std::{
    fs,
    io::{self, Read},
    path::Path,
    time::{Duration, SystemTime},
};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Diagnostic {
    Missing,
    Privacy,
    Locked,
    Failed,
}
impl From<io::Error> for Diagnostic {
    fn from(e: io::Error) -> Self {
        match e.kind() {
            io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => Self::Missing,
            io::ErrorKind::PermissionDenied if cfg!(windows) => Self::Locked,
            io::ErrorKind::PermissionDenied => Self::Privacy,
            io::ErrorKind::ResourceBusy | io::ErrorKind::WouldBlock => Self::Locked,
            _ => Self::Failed,
        }
    }
}
impl From<rusqlite::Error> for Diagnostic {
    fn from(e: rusqlite::Error) -> Self {
        match e.sqlite_error().map(|e| e.extended_code & 255) {
            Some(5 | 6) => Self::Locked,
            Some(3 | 23) => Self::Privacy,
            _ => Self::Failed,
        }
    }
}
#[derive(PartialEq)]
struct Stamp(u64, SystemTime, u64, u64, i64, i64);
fn stamp(p: &Path) -> Result<Stamp, Diagnostic> {
    let m = fs::symlink_metadata(p)?;
    if !m.is_file() {
        return Err(Diagnostic::Failed);
    }
    #[cfg(unix)]
    let ids = {
        use std::os::unix::fs::MetadataExt;
        (m.dev(), m.ino(), m.ctime(), m.ctime_nsec())
    };
    #[cfg(not(unix))]
    let ids = (0, 0, 0, 0);
    Ok(Stamp(m.len(), m.modified()?, ids.0, ids.1, ids.2, ids.3))
}
fn signatures(p: &Path) -> Result<(Stamp, Option<Stamp>), Diagnostic> {
    let journal = companion(p, "-journal");
    if journal.try_exists()? {
        stamp(&journal)?;
        let mut buf = Vec::new();
        fs::File::open(journal)?.take(8).read_to_end(&mut buf)?;
        if buf.iter().any(|b| *b != 0) {
            return Err(Diagnostic::Locked);
        }
    }
    let wal = companion(p, "-wal");
    Ok((
        stamp(p)?,
        wal.try_exists()?.then(|| stamp(&wal)).transpose()?,
    ))
}
pub struct Snapshot {
    db: Connection,
    _dir: tempfile::TempDir,
}
impl Snapshot {
    pub fn inspect(p: &Path) -> Result<Self, Diagnostic> {
        for _ in 0..3 {
            match Self::attempt(p) {
                Err(Diagnostic::Locked) => continue,
                other => return other,
            }
        }
        Err(Diagnostic::Locked)
    }
    fn attempt(p: &Path) -> Result<Self, Diagnostic> {
        let before = signatures(p)?;
        let dir = tempfile::tempdir()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700))?;
        }
        let copy = dir.path().join("snapshot.db");
        fs::copy(p, &copy)?;
        if before.1.is_some() {
            fs::copy(companion(p, "-wal"), companion(&copy, "-wal")).map_err(|e| {
                if e.kind() == io::ErrorKind::NotFound {
                    Diagnostic::Locked
                } else {
                    e.into()
                }
            })?;
        }
        if signatures(p)? != before {
            return Err(Diagnostic::Locked);
        }
        let db = Connection::open_with_flags(copy, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        db.busy_timeout(Duration::from_millis(250))?;
        db.execute_batch("PRAGMA trusted_schema=OFF;PRAGMA query_only=ON;")?;
        db.query_row("PRAGMA schema_version", [], |_| Ok(()))?;
        Ok(Self { db, _dir: dir })
    }
    pub fn connection(&self) -> &Connection {
        &self.db
    }
}

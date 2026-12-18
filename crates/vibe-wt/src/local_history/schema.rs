use super::*;

const DDL: &str = "BEGIN IMMEDIATE;
CREATE TABLE IF NOT EXISTS blobs(hash TEXT PRIMARY KEY, pack TEXT, pos INTEGER NOT NULL,
 span INTEGER NOT NULL, size INTEGER NOT NULL, binary INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS packed ON blobs(pack,pos);
CREATE TABLE IF NOT EXISTS entries(
 id INTEGER PRIMARY KEY AUTOINCREMENT, created INTEGER NOT NULL, updated INTEGER NOT NULL,
 wt TEXT NOT NULL, path TEXT NOT NULL, old_path TEXT, op TEXT, reason TEXT NOT NULL, label TEXT,
 hash TEXT REFERENCES blobs(hash), deleted INTEGER NOT NULL DEFAULT 0,
 added INTEGER NOT NULL DEFAULT 0, removed INTEGER NOT NULL DEFAULT 0,
 secret_renamed INTEGER NOT NULL DEFAULT 0);
CREATE INDEX IF NOT EXISTS timeline ON entries(wt,path,id);
CREATE INDEX IF NOT EXISTS refs ON entries(hash);
PRAGMA user_version=1; COMMIT;";

pub(super) fn private_dir(p: &Path) -> WtResult<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder
        .recursive(true)
        .create(p)
        .map_err(|e| WtError::io(p, e))?;
    if !fs::symlink_metadata(p)
        .map_err(|e| WtError::io(p, e))?
        .is_dir()
    {
        return Err(invalid("expected directory"));
    }
    restrict(p, 0o700)
}
fn restrict(p: &Path, mode: u32) -> WtResult<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(p, fs::Permissions::from_mode(mode)).map_err(|e| WtError::io(p, e))?;
    }
    #[cfg(not(unix))]
    let _ = (p, mode);
    Ok(())
}
pub(super) fn regular(p: &Path, opts: &mut OpenOptions) -> WtResult<File> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        opts.custom_flags(0x00200000);
    }
    let f = opts.open(p).map_err(|e| WtError::io(p, e))?;
    if !f.metadata().map_err(|e| WtError::io(p, e))?.is_file() {
        return Err(invalid("expected regular file"));
    }
    Ok(f)
}
fn connect(path: &Path, init: bool) -> rusqlite::Result<Connection> {
    let db = Connection::open_with_flags(
        path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE | rusqlite::OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )?;
    db.busy_timeout(std::time::Duration::from_secs(5))?;
    if init {
        let result: String = db.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
        if result != "ok" {
            return Err(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CORRUPT),
                Some(result),
            ));
        }
    }
    db.execute_batch(
        "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON;",
    )?;
    if init {
        let version: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        match version {
            0 => db.execute_batch(DDL)?,
            1 => (),
            _ => return Err(rusqlite::Error::InvalidQuery),
        }
    }
    Ok(db)
}
impl LocalHistoryStore {
    pub fn open_git(common: &Path, prefs: HistoryPrefs) -> WtResult<Self> {
        Self::open_at(&common.join("vwt/history"), prefs)
    }
    pub fn open_nogit(env: &WtEnv, prefs: HistoryPrefs) -> WtResult<Self> {
        Self::open_at(
            &env.history_nogit_dir()
                .ok_or_else(|| invalid("missing history data directory"))?,
            prefs,
        )
    }
    pub fn open_at(root: &Path, prefs: HistoryPrefs) -> WtResult<Self> {
        private_dir(root)?;
        let mut store = Self {
            root: root.to_owned(),
            prefs,
            warnings: vec![],
        };
        let _guard = store.lock()?;
        private_dir(&root.join("blobs"))?;
        let path = root.join("index.db");
        let prepare = || {
            regular(&path, OpenOptions::new().write(true).create(true))?;
            restrict(&path, 0o600)
        };
        prepare()?;
        match connect(&path, true) {
            Ok(_) => (),
            Err(e)
                if matches!(
                    e.sqlite_error_code(),
                    Some(rusqlite::ErrorCode::DatabaseCorrupt | rusqlite::ErrorCode::NotADatabase)
                ) =>
            {
                let backup_dir = root.join(format!(
                    "corrupt-{}-{}",
                    now(),
                    crate::ops_journal::next_op_id()
                ));
                private_dir(&backup_dir)?;
                for name in ["index.db", "index.db-wal", "index.db-shm"] {
                    let src = root.join(name);
                    match fs::rename(&src, backup_dir.join(name)) {
                        Ok(()) => (),
                        Err(e) if e.kind() == io::ErrorKind::NotFound && name != "index.db" => (),
                        Err(e) => return Err(WtError::io(&src, e)),
                    }
                }
                store.warnings.push(StoreWarning::Quarantined {
                    backup_dir,
                    reason: e.to_string(),
                });
                prepare()?;
                connect(&path, true).wt()?;
            }
            Err(e) => return Err(invalid(e)),
        }
        Ok(store)
    }
    // Extend SQLite's writer serialization to pack publication, reads and post-commit unlink.
    fn lock(&self) -> WtResult<File> {
        let p = self.root.join("store.lock");
        let f = regular(&p, OpenOptions::new().read(true).write(true).create(true))?;
        f.lock().map_err(|e| WtError::io(&p, e))?;
        Ok(f)
    }
    pub(super) fn db(&self) -> WtResult<(File, Connection)> {
        let guard = self.lock()?;
        let db = connect(&self.root.join("index.db"), false).wt()?;
        Ok((guard, db))
    }
}

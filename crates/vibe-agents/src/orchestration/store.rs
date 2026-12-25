#![deny(unsafe_code)]
use super::*;
use rusqlite::{Connection, ErrorCode, TransactionBehavior};
use std::{fs, io::Read, path::Path};
pub const VERSION: i64 = 2;

fn private(path: &Path, dir: bool) -> Result<()> {
    let m = path.symlink_metadata()?;
    if (dir && !m.is_dir()) || (!dir && !m.is_file()) {
        return Err(Error::Invalid("unsafe_path"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        if !dir && m.nlink() != 1 {
            return Err(Error::Invalid("linked_file"));
        }
        fs::set_permissions(
            path,
            fs::Permissions::from_mode(if dir { 0o700 } else { 0o600 }),
        )?;
    }
    Ok(())
}
fn migrate(db: &mut Connection) -> Result<bool> {
    let version = |c: &Connection| c.query_row("pragma user_version", [], |r| r.get::<_, i64>(0));
    if version(db)? > VERSION {
        db.execute_batch("PRAGMA query_only=ON")?;
        return Ok(true);
    }
    db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;")?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let v = version(&tx)?;
    if v > VERSION {
        return Err(Error::Invalid("version_skew"));
    }
    if v < VERSION {
        tx.execute_batch(
            "DROP TRIGGER IF EXISTS delivered; DROP VIEW IF EXISTS pending_delivery;",
        )?;
        if v < 1 {
            tx.execute_batch("CREATE TABLE IF NOT EXISTS runs(id TEXT PRIMARY KEY,data TEXT NOT NULL);
 CREATE TABLE binding(actor TEXT PRIMARY KEY,run TEXT,generation INTEGER);
 CREATE TABLE request_key(actor TEXT,id TEXT,fingerprint TEXT,receipt TEXT,PRIMARY KEY(actor,id));
 CREATE TABLE IF NOT EXISTS dispatch_context(id TEXT PRIMARY KEY,run TEXT,pane TEXT,incarnation TEXT,state TEXT);
 CREATE TABLE delivery(id TEXT PRIMARY KEY,recipient TEXT,delivered_ms INTEGER);
 CREATE TABLE delegation(source TEXT,target TEXT,message TEXT,start INTEGER,end INTEGER,PRIMARY KEY(source,target));
 CREATE TABLE sequence(item INTEGER PRIMARY KEY AUTOINCREMENT);")?;
        }
        if v < 2 && !tx.column_exists(None, "dispatch_context", "answer_delivery_id")? {
            tx.execute_batch("ALTER TABLE dispatch_context ADD COLUMN answer_delivery_id TEXT")?;
        }
        tx.execute_batch("CREATE INDEX IF NOT EXISTS resources ON dispatch_context(pane, incarnation,(state='released'));
 CREATE VIEW pending_delivery AS SELECT * FROM delivery WHERE delivered_ms IS NULL;
 CREATE TRIGGER delivered INSTEAD OF UPDATE ON pending_delivery BEGIN UPDATE delivery SET delivered_ms=new.delivered_ms WHERE id=old.id; END;")?;
        tx.pragma_update(None, "user_version", VERSION)?;
    }
    tx.commit()?;
    Ok(false)
}
fn connect(path: &Path) -> Result<(Connection, bool)> {
    let mut file = fs::OpenOptions::new();
    file.read(true).write(true).create(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        file.mode(0o600);
    }
    let mut f = file.open(path)?;
    private(path, false)?;
    if f.metadata()?.len() > 0 {
        let mut header = [0; 16];
        if f.read(&mut header)? != 16 || &header != b"SQLite format 3\0" {
            return Err(Error::Invalid("corrupt_header"));
        }
    }
    let mut db = Connection::open(path)?;
    let ahead = migrate(&mut db)?;
    Ok((db, ahead))
}
/// `dir` must be a dedicated application-owned directory, never a shared parent.
pub(super) fn open(dir: &Path) -> Result<(Connection, bool, i64)> {
    fs::create_dir_all(dir)?;
    private(dir, true)?;
    let path = dir.join("orch.db");
    let secure = || -> Result<()> {
        for suffix in ["", "-wal", "-shm", "-journal"] {
            let p = dir.join(format!("orch.db{suffix}"));
            match p.symlink_metadata() {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                _ => private(&p, false)?,
            }
        }
        Ok(())
    };
    secure()?;
    let (db, ahead) = match connect(&path) {
        Err(Error::Invalid("corrupt_header"))
        | Err(Error::Sql(rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error {
                code: ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase,
                ..
            },
            _,
        ))) => {
            let mut stamp = now();
            while dir.join(format!("orch.db.corrupt-{stamp}")).try_exists()? {
                stamp += 1;
            }
            for suffix in ["", "-wal", "-shm", "-journal"] {
                let src = dir.join(format!("orch.db{suffix}"));
                if src.try_exists()? {
                    let dst = dir.join(format!("orch.db.corrupt-{stamp}{suffix}"));
                    if dst.try_exists()? {
                        return Err(Error::Invalid("quarantine_conflict"));
                    }
                    fs::rename(src, dst)?;
                }
            }
            connect(&path)?
        }
        other => other?,
    };
    secure()?;
    let mut high = 0;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        if let Some(t) = name
            .to_str()
            .and_then(|n| n.strip_prefix("orch.db.corrupt-"))
            .and_then(|s| s.parse::<i64>().ok())
        {
            high = high.max(t)
        }
    }
    Ok((db, ahead, high))
}
pub(super) fn memory() -> Result<Connection> {
    let mut c = Connection::open_in_memory()?;
    migrate(&mut c)?;
    Ok(c)
}

pub fn answer_delivery(db: &Connection, id: &str) -> Result<Option<String>> {
    if !db.column_exists(None, "dispatch_context", "answer_delivery_id")? {
        return Ok(None);
    }
    Ok(db.query_row(
        "SELECT answer_delivery_id FROM dispatch_context WHERE id=?",
        [id],
        |r| r.get(0),
    )?)
}

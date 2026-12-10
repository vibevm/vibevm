//! Verify identity before any persistent pragma or schema write.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use super::{Durability, JournalCapability, Store, journal, meta};
use crate::{Error, Result, platform};
use rusqlite::{Connection, ErrorCode, OpenFlags, TransactionBehavior};
use std::{path::Path, time::Duration};
const SCHEMA: &str = include_str!("schema_v1.sql");
const TIMEOUT: Duration = Duration::from_secs(5);
fn signature(c: &Connection) -> rusqlite::Result<Vec<(String, String)>> {
    let mut stmt = c.prepare("SELECT name,coalesce(sql,'') FROM sqlite_schema ORDER BY name")?;
    stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect()
}
fn initialized(c: &Connection, allow_empty: bool) -> Result<bool> {
    let sig = signature(c)?;
    if allow_empty && sig.is_empty() {
        return Ok(false);
    }
    let reference = Connection::open_in_memory()?;
    reference.execute_batch(SCHEMA)?;
    if sig != signature(&reference)? || meta::get(c, "schema_version")?.as_deref() != Some("1") {
        return Err(Error::Schema);
    }
    meta::revision(c)?;
    Ok(true)
}
// SQLite expects URI paths to use forward slashes; escape URI syntax in filenames.
fn immutable_uri(path: &Path) -> Result<String> {
    let s = path.to_str().ok_or(Error::Invalid("non-text path"))?;
    #[cfg(windows)]
    let s = format!("/{}", s.replace('\\', "/"));
    Ok(format!(
        "file:{}?immutable=1",
        s.replace('%', "%25")
            .replace('#', "%23")
            .replace('?', "%3F")
    ))
}
fn reader(path: &Path, immutable: bool) -> Result<Store> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NOFOLLOW;
    let conn = if immutable {
        Connection::open_with_flags(immutable_uri(path)?, flags | OpenFlags::SQLITE_OPEN_URI)?
    } else {
        Connection::open_with_flags(path, flags)?
    };
    conn.busy_timeout(TIMEOUT)?;
    conn.execute_batch("PRAGMA trusted_schema=OFF;")?;
    initialized(&conn, false).map_err(|e| match e {
        Error::Sql(ref sql)
            if matches!(
                sql.sqlite_error_code(),
                Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt)
            ) =>
        {
            Error::Schema
        }
        e => e,
    })?;
    let journal = if immutable {
        "wal"
    } else {
        let mode: String = conn.query_row("PRAGMA journal_mode", [], |r| r.get(0))?;
        match mode.as_str() {
            "wal" => "wal",
            "delete" => "delete",
            _ => return Err(Error::Invalid("unsupported journal mode")),
        }
    };
    Ok(Store { conn, journal })
}
fn existing_reader(path: &Path) -> Result<Store> {
    if !platform::sidecars(path)? && platform::wal_header(path)? {
        // A normal read-only schema query can create both WAL companions, even on a clean DB.
        let result = reader(path, true);
        if !platform::sidecars(path)? {
            return result;
        }
        // A writer appeared while validating. Never serve an immutable view of its WAL.
        drop(result);
    }
    reader(path, false)
}
fn bootstrap(conn: &mut Connection, empty: bool) -> Result<()> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if !initialized(&tx, empty)? {
        tx.execute_batch(SCHEMA)?;
        tx.execute("INSERT INTO _root VALUES(0,jsonb('{}'))", [])?;
        let now = meta::now()?.to_string();
        for (k, v) in [
            ("schema_version", "1"),
            ("revision", "0"),
            ("created_at_ms", &now),
            ("updated_at_ms", &now),
        ] {
            meta::set(&tx, k, v)?;
        }
    }
    tx.commit()?;
    Ok(())
}
impl Store {
    /// Open a private database by absolute path, creating its directory if needed.
    pub fn open(path: &Path) -> Result<Self> {
        Self::open_with_durability(path, Durability::Normal)
    }
    /// Open a writable connection with an explicit synchronization policy.
    pub fn open_with_durability(path: &Path, durability: Durability) -> Result<Self> {
        Self::open_configured(path, durability, || Ok(JournalCapability::Probe))
    }
    /// Inject a host capability check; permission and contention errors propagate unchanged.
    pub fn open_with_capability(
        path: &Path,
        cap: impl FnOnce() -> Result<JournalCapability>,
    ) -> Result<Self> {
        Self::open_configured(path, Durability::Normal, cap)
    }
    fn open_configured(
        path: &Path,
        durability: Durability,
        cap: impl FnOnce() -> Result<JournalCapability>,
    ) -> Result<Self> {
        let path = platform::normalized(path)?;
        platform::database(path)?;
        let cap = cap()?;
        let end = std::time::Instant::now() + TIMEOUT;
        let mut pause = Duration::from_millis(2);
        loop {
            match Self::open_attempt(path, durability, cap) {
                Err(Error::Sql(ref e))
                    if matches!(
                        e.sqlite_error_code(),
                        Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked)
                    ) && std::time::Instant::now() < end =>
                {
                    std::thread::sleep(pause);
                    pause = (pause * 2).min(Duration::from_millis(64));
                }
                result => return result,
            }
        }
    }
    fn open_attempt(path: &Path, durability: Durability, cap: JournalCapability) -> Result<Self> {
        let empty = std::fs::metadata(path)?.len() == 0;
        if !empty {
            existing_reader(path)?;
        }
        let mut conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )?;
        conn.busy_timeout(TIMEOUT)?;
        conn.execute_batch(
            "PRAGMA foreign_keys=ON;PRAGMA temp_store=MEMORY;PRAGMA trusted_schema=OFF;",
        )?;
        conn.execute_batch(match durability {
            Durability::Normal => "PRAGMA synchronous=NORMAL",
            Durability::Full => "PRAGMA synchronous=FULL",
        })?;
        // Publish the schema in the first transaction, before WAL negotiation can expose an empty SQLite header.
        bootstrap(&mut conn, empty)?;
        let journal = journal::negotiate(&mut conn, cap)?;
        Ok(Self { conn, journal })
    }
    /// Open only an existing, initialized private database. A checkpointed WAL with no
    /// companions is read as immutable. Reopen to observe a writer started later.
    pub fn open_existing(path: &Path) -> Result<Option<Self>> {
        let path = platform::normalized(path)?;
        if !platform::existing_database(path)? {
            return Ok(None);
        }
        existing_reader(path).map(Some)
    }
    /// SQLite's actual synchronous setting on this connection.
    pub fn synchronous_mode(&self) -> Result<i64> {
        Ok(self
            .conn
            .query_row("PRAGMA synchronous", [], |r| r.get(0))?)
    }
}

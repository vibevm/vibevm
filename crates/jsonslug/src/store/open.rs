//! Verify identity before any persistent pragma or schema write.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use super::{JournalCapability, Store, journal, meta};
use crate::{Error, Result, platform};
use rusqlite::{Connection, OpenFlags, TransactionBehavior};
use std::{path::Path, time::Duration};
const SCHEMA: &str = include_str!("schema_v1.sql");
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
impl Store {
    /// Open a private database by absolute path, creating its directory if needed.
    pub fn open(path: &Path) -> Result<Self> {
        Self::open_with_capability(path, || Ok(JournalCapability::Probe))
    }
    /// Inject a host capability check; permission and contention errors propagate unchanged.
    pub fn open_with_capability(
        path: &Path,
        cap: impl FnOnce() -> Result<JournalCapability>,
    ) -> Result<Self> {
        platform::database(path)?;
        let empty = std::fs::metadata(path)?.len() == 0;
        let flags = OpenFlags::SQLITE_OPEN_NOFOLLOW;
        if !empty {
            platform::inspect(path, |candidate| {
                let ro = Connection::open_with_flags(
                    candidate,
                    flags | OpenFlags::SQLITE_OPEN_READ_ONLY,
                )?;
                initialized(&ro, false)
            })?;
        }
        let mut conn = Connection::open_with_flags(
            path,
            flags | OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE,
        )?;
        conn.busy_timeout(Duration::from_millis(5000))?;
        conn.execute_batch("PRAGMA foreign_keys=ON;PRAGMA temp_store=MEMORY;PRAGMA synchronous=NORMAL;PRAGMA trusted_schema=OFF;")?;
        initialized(&conn, empty)?;
        let journal = journal::negotiate(&mut conn, cap()?)?;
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
        Ok(Self { conn, journal })
    }
}

//! Journal downgrade requires positive evidence, not merely a failed PRAGMA.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use crate::{Error, Result};
use rusqlite::{Connection, TransactionBehavior, ffi};
/// Result of a host's shared-memory capability check. Unknown means try WAL.
/// ```
/// use jsonslug::JournalCapability;
/// assert_ne!(JournalCapability::Probe, JournalCapability::SharedMemoryUnsupported);
/// ```
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum JournalCapability {
    Probe,
    SharedMemoryUnsupported,
}
fn select(c: &Connection, mode: &'static str) -> Result<&'static str> {
    let q = match mode {
        "wal" => "PRAGMA journal_mode=WAL",
        _ => "PRAGMA journal_mode=DELETE",
    };
    let got: String = c.query_row(q, [], |r| r.get(0))?;
    if got != mode {
        return Err(Error::Invalid(
            "SQLite did not grant requested journal mode",
        ));
    }
    Ok(mode)
}
fn probe(c: &mut Connection) -> Result<()> {
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute("CREATE TABLE __jsonslug_wal_probe(n INTEGER)", [])?;
    tx.execute("INSERT INTO __jsonslug_wal_probe VALUES(1)", [])?;
    let n: i64 = tx.query_row("SELECT n FROM __jsonslug_wal_probe", [], |r| r.get(0))?;
    if n != 1 {
        return Err(Error::Invalid("journal probe read mismatch"));
    }
    tx.rollback()?;
    Ok(())
}
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "unsafe-gate: read the VFS errno from a live, exclusively borrowed SQLite connection"
)]
#[allow(unsafe_code)]
fn unsupported(c: &Connection, e: &Error) -> bool {
    let Error::Sql(rusqlite::Error::SqliteFailure(code, _)) = e else {
        return false;
    };
    if !matches!(
        code.extended_code,
        ffi::SQLITE_IOERR_SHMMAP | ffi::SQLITE_IOERR_SHMOPEN
    ) {
        return false;
    }
    // SAFETY: this call neither retains the handle nor changes SQLite state.
    let errno = unsafe { ffi::sqlite3_system_errno(c.handle()) };
    #[cfg(unix)]
    {
        errno == libc::ENOTSUP || errno == libc::ENOSYS
    }
    #[cfg(windows)]
    {
        matches!(errno, 50 | 120)
    }
}
pub(super) fn negotiate(c: &mut Connection, cap: JournalCapability) -> Result<&'static str> {
    if cap == JournalCapability::Probe {
        match select(c, "wal").and_then(|_| probe(c)) {
            Ok(()) => return Ok("wal"),
            Err(e) if unsupported(c, &e) => (),
            Err(e) => return Err(e),
        }
    }
    select(c, "delete")?;
    probe(c)?;
    Ok("delete")
}
impl super::Store {
    /// Journal mode actually granted by SQLite and verified by a write/read probe.
    pub fn effective_journal_mode(&self) -> &'static str {
        self.journal
    }
}

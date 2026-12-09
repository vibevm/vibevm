//! Decimal text avoids SQLite's signed 64-bit ceiling.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use crate::{Error, Result};
use rusqlite::{Connection, OptionalExtension};
pub(super) fn get(c: &Connection, k: &str) -> Result<Option<String>> {
    Ok(
        c.query_row("SELECT val FROM _meta WHERE key=?", [k], |r| r.get(0))
            .optional()?,
    )
}
pub(super) fn set(c: &Connection, k: &str, v: &str) -> Result<()> {
    c.execute(
        "INSERT INTO _meta VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET val=excluded.val",
        [k, v],
    )?;
    Ok(())
}
pub(super) fn revision(c: &Connection) -> Result<u64> {
    let text = get(c, "revision")?.ok_or(Error::Schema)?;
    let n = text.parse::<u64>().map_err(|_| Error::Schema)?;
    if n.to_string() != text {
        return Err(Error::Schema);
    }
    Ok(n)
}
pub(super) fn now() -> Result<i64> {
    let time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| Error::Invalid("clock before Unix epoch"))?;
    i64::try_from(time.as_millis()).map_err(|_| Error::Invalid("timestamp overflow"))
}
impl super::Store {
    /// Read the committed revision from this connection.
    pub fn revision(&self) -> Result<u64> {
        revision(&self.conn)
    }
}

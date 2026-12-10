//! FTS syntax never comes from the caller: only quoted token phrases do.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use crate::{Error, Result};
use rusqlite::{Connection, params};
use serde_json::Value;
pub(super) fn search(c: &Connection, n: &str, q: &str, limit: i64) -> Result<Vec<Value>> {
    if q.contains('\0') || q.len() > 4096 || limit < 0 {
        return Err(Error::Invalid("invalid search arguments"));
    }
    if !q.chars().any(char::is_alphanumeric) {
        return Ok(vec![]);
    }
    let literal = q
        .split_whitespace()
        .map(|t| format!("\"{}\"", t.replace('"', "\"\"")))
        .collect::<Vec<_>>()
        .join(" AND ");
    let mut st=c.prepare("SELECT json(i.doc) FROM _fts JOIN _items i ON i.id=_fts.rowid WHERE _fts MATCH ? AND i.collection=? ORDER BY rank,i.item_key LIMIT ?")?;
    super::read::values(st.query(params![literal, n, limit])?)
}

//! FTS row ids always refer to stable item ids, never the mutable revision.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use crate::{CollectionSpec, Result, model::path};
use rusqlite::{Transaction, params};
use serde_json::Value;
pub(super) fn replace(
    tx: &Transaction<'_>,
    spec: &CollectionSpec,
    id: i64,
    item: &Value,
) -> Result<()> {
    tx.execute("DELETE FROM _fts WHERE rowid=?", [id])?;
    let body = spec
        .fts_paths
        .iter()
        .filter_map(|p| path::resolve(item, p).and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join(" ");
    if !spec.fts_paths.is_empty() {
        tx.execute(
            "INSERT INTO _fts(rowid,body) VALUES(?,?)",
            params![id, body],
        )?;
    }
    Ok(())
}

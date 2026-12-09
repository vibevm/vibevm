//! Diff each collection so unchanged items keep their original rowid and revision.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use crate::{CollectionSpec, Result};
use rusqlite::{Connection, Transaction, params};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
pub(super) fn specs(c: &Connection) -> Result<BTreeMap<String, CollectionSpec>> {
    let mut stmt =
        c.prepare("SELECT name,index_paths,fts_paths FROM _collections ORDER BY name")?;
    let mut rows = stmt.query([])?;
    let mut map = BTreeMap::new();
    while let Some(r) = rows.next()? {
        let name: String = r.get(0)?;
        map.insert(
            name.clone(),
            CollectionSpec {
                name,
                index_paths: serde_json::from_str(&r.get::<_, String>(1)?)?,
                fts_paths: serde_json::from_str(&r.get::<_, String>(2)?)?,
            },
        );
    }
    Ok(map)
}
pub(super) fn rows(c: &Connection, name: &str) -> Result<BTreeMap<String, (i64, Value)>> {
    let mut stmt =
        c.prepare("SELECT item_key,id,json(doc) FROM _items WHERE collection=? ORDER BY item_key")?;
    let mut rows = stmt.query([name])?;
    let mut map = BTreeMap::new();
    while let Some(r) = rows.next()? {
        map.insert(
            r.get(0)?,
            (r.get(1)?, serde_json::from_str(&r.get::<_, String>(2)?)?),
        );
    }
    Ok(map)
}
pub(super) fn remove(tx: &Transaction<'_>, id: i64) -> Result<()> {
    tx.execute("DELETE FROM _fts WHERE rowid=?", [id])?;
    tx.execute("DELETE FROM _items WHERE id=?", [id])?;
    Ok(())
}
pub(super) fn sync(
    tx: &Transaction<'_>,
    spec: &CollectionSpec,
    values: &Map<String, Value>,
    reindex: bool,
    rev: u64,
    now: i64,
) -> Result<()> {
    let mut old = rows(tx, &spec.name)?;
    for (key, value) in values {
        let previous = old.remove(key);
        let id=match previous {Some((id,doc)) if doc==*value=>{if !reindex {continue} id},_=>tx.query_row("INSERT INTO _items(collection,item_key,doc,rev,updated_at_ms) VALUES(?,?,jsonb(?),?,?) ON CONFLICT(collection,item_key) DO UPDATE SET doc=excluded.doc, rev=excluded.rev, updated_at_ms=excluded.updated_at_ms RETURNING id",params![spec.name,key,value,rev.to_be_bytes(),now],|r|r.get(0))?};
        super::index::replace(tx, spec, key, value)?;
        super::fts::replace(tx, spec, id, value)?;
    }
    for (_, (id, _)) in old {
        remove(tx, id)?;
    }
    Ok(())
}

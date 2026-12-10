//! A document consists of root fields and the maps declared by collection specs.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use super::{Store, items, meta};
use crate::{CollectionSpec, Error, Result, WriteResult};
use rusqlite::{Connection, Transaction, TransactionBehavior, params};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
fn document(c: &Connection, specs: &BTreeMap<String, CollectionSpec>) -> Result<Value> {
    let raw: String = c.query_row("SELECT json(doc) FROM _root WHERE slot=0", [], |r| r.get(0))?;
    let mut root: Map<String, Value> = serde_json::from_str(&raw)?;
    for name in specs.keys() {
        let values = items::rows(c, name)?
            .into_iter()
            .map(|(key, (_, v))| (key, v))
            .collect();
        root.insert(name.clone(), Value::Object(values));
    }
    Ok(Value::Object(root))
}
impl Store {
    /// Reassemble a consistent document from a single read snapshot.
    pub fn document(&self) -> Result<Value> {
        Ok(self.snapshot()?.1)
    }
    /// Read the revision and the document from the same committed transaction.
    pub fn snapshot(&self) -> Result<(u64, Value)> {
        let tx = self.conn.unchecked_transaction()?;
        let revision = meta::revision(&tx)?;
        let doc = document(&tx, &items::specs(&tx)?)?;
        tx.commit()?;
        Ok((revision, doc))
    }
    /// Whether a successful bootstrap recorded this marker.
    pub fn has_init_marker(&self, marker_key: &str) -> Result<bool> {
        Ok(meta::get(&self.conn, &super::marker(marker_key)?)?.is_some())
    }
    /// Revision of the last successfully published projection, if any.
    pub fn projection_revision(&self) -> Result<Option<u64>> {
        meta::get(&self.conn, "projection_rev")?
            .map(|s| s.parse().map_err(|_| Error::Schema))
            .transpose()
    }
    /// Replace the logical document, checking a supplied expected revision even on a no-op.
    pub fn write_json(
        &mut self,
        bytes: &[u8],
        specs: &[CollectionSpec],
        expected_rev: Option<u64>,
    ) -> Result<WriteResult> {
        let value = super::import::parse(bytes)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let result = apply(&tx, &value, specs, expected_rev)?;
        tx.commit()?;
        Ok(result)
    }
}
pub(super) fn apply(
    tx: &Transaction<'_>,
    value: &Value,
    specs: &[CollectionSpec],
    expected: Option<u64>,
) -> Result<WriteResult> {
    let rev = meta::revision(tx)?;
    if let Some(expected) = expected
        && expected != rev
    {
        return Err(Error::Conflict {
            expected,
            actual: rev,
        });
    }
    let mut root = value
        .as_object()
        .ok_or(Error::Invalid("document must be an object"))?
        .clone();
    if root.contains_key("_projection") {
        return Err(Error::Invalid("reserved root key"));
    }
    let old = items::specs(tx)?;
    let mut next = BTreeMap::new();
    for spec in specs {
        if spec.name.is_empty()
            || spec.name == "_projection"
            || !root.get(&spec.name).is_some_and(Value::is_object)
            || next.insert(spec.name.clone(), spec.clone()).is_some()
        {
            return Err(Error::Invalid("invalid, duplicate or absent collection"));
        }
        for paths in [&spec.index_paths, &spec.fts_paths] {
            if paths.iter().any(String::is_empty)
                || paths.iter().collect::<BTreeSet<_>>().len() != paths.len()
            {
                return Err(Error::Invalid("empty or duplicate field path"));
            }
        }
    }
    if old == next && document(tx, &old)? == *value {
        return Ok(WriteResult {
            revision: rev,
            changed: false,
        });
    }
    let rev = rev.checked_add(1).ok_or(Error::Overflow)?;
    let now = meta::now()?;
    for name in next.keys() {
        root.remove(name);
    }
    tx.execute(
        "UPDATE _root SET doc=jsonb(?) WHERE slot=0",
        [Value::Object(root)],
    )?;
    for name in old.keys().filter(|n| !next.contains_key(*n)) {
        for (_, (id, _)) in items::rows(tx, name)? {
            items::remove(tx, id)?;
        }
        tx.execute("DELETE FROM _collections WHERE name=?", [name])?;
    }
    for spec in specs {
        let reindex = old.get(&spec.name) != Some(spec);
        if reindex {
            tx.execute("INSERT INTO _collections VALUES(?,?,?) ON CONFLICT(name) DO UPDATE SET index_paths=excluded.index_paths,fts_paths=excluded.fts_paths",params![spec.name,serde_json::to_string(&spec.index_paths)?,serde_json::to_string(&spec.fts_paths)?])?;
        }
        items::sync(
            tx,
            spec,
            value[&spec.name]
                .as_object()
                .ok_or(Error::Invalid("collection must be a map"))?,
            reindex,
            rev,
            now,
        )?;
    }
    meta::set(tx, "revision", &rev.to_string())?;
    meta::set(tx, "updated_at_ms", &now.to_string())?;
    Ok(WriteResult {
        revision: rev,
        changed: true,
    })
}

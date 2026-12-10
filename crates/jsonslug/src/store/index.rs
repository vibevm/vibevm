//! Keep comparisons typed: null, false and true are distinct even though none needs a payload.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use crate::{CollectionSpec, Result, model::path};
use rusqlite::{Transaction, params, types::Value as Scalar};
use serde_json::Value;
pub(super) fn replace(
    tx: &Transaction<'_>,
    spec: &CollectionSpec,
    key: &str,
    item: &Value,
) -> Result<()> {
    tx.execute(
        "DELETE FROM _idx WHERE collection=? AND item_key=?",
        params![spec.name, key],
    )?;
    for field in &spec.index_paths {
        let (tag, v) = match path::resolve(item, field) {
            None | Some(Value::Null) => (0, Scalar::Integer(0)),
            Some(Value::Bool(b)) => (if *b { 2 } else { 1 }, Scalar::Integer(0)),
            Some(Value::Number(n)) if let Some(i) = n.as_i64() => (3, Scalar::Integer(i)),
            Some(Value::String(s)) => (4, Scalar::Text(s.clone())),
            _ => (5, Scalar::Integer(0)), // jaq-only domain; never compare this payload.
        };
        tx.execute(
            "INSERT INTO _idx VALUES(?,?,?,?,?)",
            params![spec.name, field, tag, v, key],
        )?;
    }
    Ok(())
}

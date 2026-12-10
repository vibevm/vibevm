//! Apply a path edit without splitting the read and write transactions.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use super::grammar::Change;
use crate::{Error, Result, Store, WriteResult, store};
use serde_json::{Map, Value};
fn patch(v: &mut Value, delta: Value) {
    if let Value::Object(m) = delta {
        if !v.is_object() {
            *v = Value::Object(Map::new())
        }
        if let Some(obj) = v.as_object_mut() {
            for (k, val) in m {
                if val.is_null() {
                    obj.remove(&k);
                } else {
                    patch(obj.entry(k).or_insert(Value::Null), val)
                }
            }
        }
    } else {
        *v = delta
    }
}
fn edit(v: &mut Value, p: &[String], change: Change) -> Result<()> {
    if p.is_empty() {
        match change {
            Change::Set(value) => *v = value,
            Change::Patch(d) if d.is_object() => patch(v, d),
            _ => return Err(Error::Invalid("invalid root deletion or patch")),
        }
        return Ok(());
    }
    if v.is_null() {
        if matches!(change, Change::Del) {
            return Ok(());
        }
        *v = Map::new().into()
    }
    let m = v
        .as_object_mut()
        .ok_or(Error::Invalid("path requires object"))?;
    if matches!(change, Change::Del) {
        if p.len() == 1 {
            m.remove(&p[0]);
            return Ok(());
        }
        if !m.contains_key(&p[0]) {
            return Ok(());
        }
    }
    edit(
        m.entry(p[0].clone()).or_insert(Value::Null),
        &p[1..],
        change,
    )
}
pub(super) fn mutate(
    db: &mut Store,
    p: &[String],
    change: Change,
    expected: Option<u64>,
) -> Result<WriteResult> {
    let tx = db
        .conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let specs = store::specs(&tx)?;
    let mut v = super::read::snapshot(&tx, usize::MAX, usize::MAX)?;
    edit(&mut v, p, change)?;
    let w = store::apply(&tx, &v, &specs, expected)?;
    tx.commit()?;
    Ok(w)
}

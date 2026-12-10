//! Materialize SQL results incrementally in binary key order.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use crate::{
    Error, Result,
    eval::quotas::{COUNT, OUTPUT},
    store,
};
use rusqlite::{Connection, OptionalExtension, Rows};
use serde_json::{Map, Value};
pub(super) const POINT: &str = "SELECT json(doc) FROM _items WHERE collection=? AND item_key=?";
pub(super) fn values(mut rows: Rows<'_>) -> Result<Vec<Value>> {
    let mut out = Vec::new();
    let mut bytes = 0;
    while let Some(r) = rows.next()? {
        let s = r.get_ref(0)?.as_str().map_err(|_| Error::Schema)?;
        bytes += s.len();
        if bytes > OUTPUT || out.len() == COUNT {
            return Err(Error::Limit("SQL output"));
        }
        out.push(serde_json::from_str(s)?)
    }
    Ok(out)
}
pub(super) fn collection(c: &Connection, n: &str) -> Result<bool> {
    Ok(c.query_row(
        "SELECT EXISTS(SELECT 1 FROM _collections WHERE name=?)",
        [n],
        |r| r.get(0),
    )?)
}
fn map(c: &Connection, n: &str, bytes: &mut usize, max: usize, cap: usize) -> Result<Value> {
    let mut st =
        c.prepare("SELECT item_key,json(doc) FROM _items WHERE collection=? ORDER BY item_key")?;
    let mut rows = st.query([n])?;
    let mut m = Map::new();
    while let Some(r) = rows.next()? {
        let k = r.get_ref(0)?.as_str().map_err(|_| Error::Schema)?;
        let v = r.get_ref(1)?.as_str().map_err(|_| Error::Schema)?;
        *bytes += serde_json::to_vec(k)?.len() + 1 + v.len() + usize::from(!m.is_empty());
        if *bytes > max || m.len() == cap {
            return Err(Error::Limit("SQL collection"));
        }
        m.insert(k.into(), serde_json::from_str(v)?);
    }
    Ok(m.into())
}
fn root(c: &Connection) -> Result<Value> {
    let s: String = c.query_row("SELECT json(doc) FROM _root WHERE slot=0", [], |r| r.get(0))?;
    Ok(serde_json::from_str(&s)?)
}
pub(crate) fn snapshot(c: &Connection, max: usize, cap: usize) -> Result<Value> {
    let mut doc = root(c)?;
    let mut bytes = serde_json::to_vec(&doc)?.len();
    if bytes > max {
        return Err(Error::Limit("snapshot"));
    }
    let mut count = 0;
    for s in store::specs(c)? {
        bytes += serde_json::to_vec(&s.name)?.len()
            + 3
            + usize::from(doc.as_object().is_some_and(|x| !x.is_empty()));
        let m = map(c, &s.name, &mut bytes, max, cap - count)?;
        count += m.as_object().map_or(0, Map::len);
        doc[s.name] = m;
    }
    if bytes > max {
        return Err(Error::Limit("snapshot"));
    }
    Ok(doc)
}
pub(super) fn path(c: &Connection, p: &[String]) -> Result<Value> {
    let Some((name, rest)) = p.split_first() else {
        return snapshot(c, OUTPUT, COUNT);
    };
    let (mut v, tail) = if collection(c, name)? {
        if let Some((key, tail)) = rest.split_first() {
            let raw: Option<String> = c.query_row(POINT, [name, key], |r| r.get(0)).optional()?;
            (
                raw.map(|s| serde_json::from_str(&s))
                    .transpose()?
                    .unwrap_or(Value::Null),
                tail,
            )
        } else {
            return map(c, name, &mut 2, OUTPUT, COUNT);
        }
    } else {
        (root(c)?, p)
    };
    for k in tail {
        if !(v.is_object() || v.is_null()) {
            return Err(Error::Invalid("cannot index scalar by string"));
        }
        v = v.get_mut(k).map(Value::take).unwrap_or_default();
    }
    Ok(v)
}
pub(super) fn summary(c: &Connection, n: &str, keys: bool) -> Result<Value> {
    if !keys {
        return Ok(Value::from(c.query_row(
            "SELECT count(*) FROM _items WHERE collection=?",
            [n],
            |r| r.get::<_, i64>(0),
        )?));
    }
    let mut st =
        c.prepare("SELECT json_quote(item_key) FROM _items WHERE collection=? ORDER BY item_key")?;
    Ok(Value::Array(values(st.query([n])?)?))
}

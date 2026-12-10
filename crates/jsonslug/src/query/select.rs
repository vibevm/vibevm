//! Index applicability and typed predicates are checked inside the caller's snapshot.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use super::{grammar::Op, read};
use crate::{Result, store};
use rusqlite::{Connection, params, types::Value as S};
use serde_json::Value;
macro_rules! lookup{($pred:literal)=>{concat!("SELECT json(i.doc) FROM _idx AS x JOIN _items AS i ON i.collection=x.collection AND i.item_key=x.item_key WHERE x.collection=?1 AND x.field=?2 AND ",$pred," ORDER BY x.item_key")}}
pub(super) const EQUAL: &str = lookup!("(kind,v)=(?3,?4)");
pub(super) fn select(
    c: &Connection,
    n: &str,
    path: &[String],
    op: Op,
    lit: &Value,
) -> Result<Option<Vec<Value>>> {
    let Some(field) = store::specs(c)?
        .into_iter()
        .find(|s| s.name == n)
        .and_then(|s| {
            s.index_paths.into_iter().find(|f| {
                if f.starts_with('/') {
                    f.split('/')
                        .skip(1)
                        .map(|p| p.replace("~1", "/").replace("~0", "~"))
                        .eq(path.iter().cloned())
                } else {
                    f.trim_start_matches('.')
                        .split('.')
                        .eq(path.iter().map(String::as_str))
                }
            })
        })
    else {
        return Ok(None);
    };
    let (tag, v) = match lit {
        Value::Null => (0, S::Integer(0)),
        Value::Bool(b) => (if *b { 2 } else { 1 }, S::Integer(0)),
        Value::String(s) => (4, S::Text(s.clone())),
        Value::Number(n) if let Some(i) = n.as_i64() => (3, S::Integer(i)),
        _ => return Ok(None),
    };
    if c.query_row(
        "SELECT EXISTS(SELECT 1 FROM _idx WHERE collection=? AND field=? AND kind=5)",
        [n, &field],
        |r| r.get::<_, bool>(0),
    )? {
        return Ok(None);
    }
    // jq's string functions can error on nonstrings. Do not silently drop such rows.
    if matches!(op, Op::Contains | Op::Starts)
        && (tag != 4
            || c.query_row(
                "SELECT EXISTS(SELECT 1 FROM _idx WHERE collection=? AND field=? AND kind<>4)",
                [n, &field],
                |r| r.get::<_, bool>(0),
            )?)
    {
        return Ok(None);
    }
    let sql = match op {
        Op::Eq => EQUAL,
        Op::Ne => lookup!("(kind,v)<>(?3,?4)"),
        Op::Gt => lookup!("(kind,v)>(?3,?4)"),
        Op::Lt => lookup!("(kind,v)<(?3,?4)"),
        Op::Contains => lookup!("kind=?3 AND instr(v,?4)>0"),
        Op::Starts => lookup!("kind=?3 AND instr(v,?4)=1"),
    };
    let mut stmt = c.prepare(sql)?;
    Ok(Some(read::values(stmt.query(params![n, field, tag, v])?)?))
}
pub(super) fn fallback(n: &str, p: &[String], op: Op, v: &Value) -> Result<String> {
    let field = p
        .iter()
        .map(|k| format!("[{}]", Value::String(k.clone())))
        .collect::<String>();
    let predicate = if matches!(op, Op::Starts | Op::Contains) {
        format!(".{field} | {}({v})", op.word())
    } else {
        format!(".{field} {} {v}", op.word())
    };
    Ok(format!(
        ".[{}][] | select({predicate})",
        serde_json::to_string(n)?
    ))
}

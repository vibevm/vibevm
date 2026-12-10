//! Shared database dispatch. Receipts commit in the same IMMEDIATE transaction as the edit.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use super::{Operation as Op, Request, auth::hex, projection_queue};
use crate::{
    CollectionSpec, Error, EvalRunner, Result, Store, eval::quotas, platform, query::read, store,
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
fn path_filter(p: &[String]) -> Result<String> {
    let mut s = ".".to_owned();
    for k in p {
        s.push('[');
        s.push_str(&serde_json::to_string(k)?);
        s.push(']')
    }
    Ok(s)
}
fn merge(target: &mut Value, v: &Value) {
    if let Some(obj) = v.as_object() {
        if !target.is_object() {
            *target = json!({})
        }
        for (k, v) in obj {
            if v.is_null() {
                if let Some(m) = target.as_object_mut() {
                    m.remove(k);
                }
            } else {
                merge(&mut target[k], v)
            }
        }
    } else {
        target.clone_from(v)
    }
}
fn edit(v: &mut Value, path: &[String], op: &Op) -> Result<()> {
    if let Some((head, tail)) = path.split_first() {
        if matches!(op, Op::Del { .. }) && v.is_null() {
            return Ok(());
        }
        if v.is_null() {
            *v = json!({})
        }
        let m = v
            .as_object_mut()
            .ok_or(Error::Invalid("path requires object"))?;
        if matches!(op, Op::Del { .. }) {
            if tail.is_empty() {
                m.remove(head);
                return Ok(());
            }
            if !m.contains_key(head) {
                return Ok(());
            }
        }
        return edit(m.entry(head).or_insert(Value::Null), tail, op);
    }
    match op {
        Op::Set { value, .. } => v.clone_from(value),
        Op::Patch { value, .. } => merge(v, value),
        _ => return Err(Error::Invalid("invalid root operation")),
    }
    Ok(())
}
struct Receipt {
    key: String,
    digest: String,
}
impl Receipt {
    fn new(r: &Request) -> Result<Option<Self>> {
        r.idempotency_key
            .as_ref()
            .map(|k| {
                if k.is_empty() || k.len() > 128 {
                    return Err(Error::Invalid("invalid idempotency key"));
                }
                Ok(Self {
                    key: format!("receipt:{}", hex(&Sha256::digest(k.as_bytes()))),
                    digest: hex(&Sha256::digest(serde_json::to_vec(&(&r.op, r.expected))?)),
                })
            })
            .transpose()
    }
    fn read(&self, c: &Connection) -> Result<Option<Value>> {
        let s: Option<String> = c
            .query_row("SELECT val FROM _meta WHERE key=?", [&self.key], |r| {
                r.get(0)
            })
            .optional()?;
        s.map(|s| {
            let (d, v): (String, Value) = serde_json::from_str(&s)?;
            if self.digest != d {
                return Err(Error::Invalid(
                    "idempotency key already used for a different request",
                ));
            }
            Ok(v)
        })
        .transpose()
    }
    fn record(&self, c: &Connection, v: &Value) -> Result<()> {
        let n: i64 = c.query_row(
            "SELECT count(*) FROM _meta WHERE key GLOB 'receipt:*'",
            [],
            |r| r.get(0),
        )?;
        if n >= 4096 {
            return Err(Error::Limit("idempotency receipts"));
        }
        c.execute(
            "INSERT INTO _meta VALUES(?,?)",
            [&self.key, &serde_json::to_string(&(&self.digest, v))?],
        )?;
        Ok(())
    }
}
fn change(db: &mut Store, r: &Request, runner: &EvalRunner) -> Result<(Value, bool)> {
    let receipt = Receipt::new(r)?;
    if let Some(v) = receipt
        .as_ref()
        .map(|s| s.read(&db.conn))
        .transpose()?
        .flatten()
    {
        return Ok((v, false));
    }
    let evaluated = if let Op::Eval {
        filter,
        write: true,
    } = &r.op
    {
        quotas::check_filter(filter)?;
        let tx = db.conn.unchecked_transaction()?;
        let rev = store::data_revision(&tx)?;
        let doc = read::snapshot(&tx, quotas::INPUT, usize::MAX)?;
        tx.commit()?;
        let mut values = runner.run(filter, &doc, Default::default())?;
        if values.len() != 1 {
            return Err(Error::Invalid("expected exactly one output"));
        }
        Some((rev, values.remove(0)))
    } else {
        None
    };
    let tx = db
        .conn
        .transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(v) = receipt.as_ref().map(|s| s.read(&tx)).transpose()?.flatten() {
        return Ok((v, false));
    }
    let rev = store::data_revision(&tx)?;
    if let Some(e) = r.expected
        && rev != e
    {
        return Err(Error::Conflict {
            expected: e,
            actual: rev,
        });
    }
    let mut specs = store::specs(&tx)?;
    let w = match &r.op {
        Op::Set { path, .. } | Op::Patch { path, .. } | Op::Del { path } => {
            if path.len() > 128 || path.first().is_some_and(|s| s == "_projection") {
                return Err(Error::Invalid("invalid edit path"));
            }
            let mut doc = read::snapshot(&tx, usize::MAX, usize::MAX)?;
            edit(&mut doc, path, &r.op)?;
            store::apply(&tx, &doc, &specs, r.expected)?
        }
        Op::Import {
            source,
            collection,
            fts,
        } => {
            let done: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM _meta WHERE key='init_marker')",
                [],
                |r| r.get(0),
            )?;
            if done {
                crate::WriteResult {
                    revision: rev,
                    changed: false,
                }
            } else {
                let doc = store::strict_json(&platform::bounded(source, 64 << 20)?)?;
                if let Some(name) = collection {
                    specs = vec![CollectionSpec {
                        name: name.clone(),
                        index_paths: vec![],
                        fts_paths: fts.clone(),
                    }]
                }
                let w = store::apply(&tx, &doc, &specs, r.expected)?;
                tx.execute("INSERT INTO _meta VALUES('init_marker','1')", [])?;
                w
            }
        }
        Op::Eval { .. } => {
            let (expected, doc) = evaluated.ok_or(Error::Invalid("missing evaluation"))?;
            store::apply(&tx, &doc, &specs, Some(expected))?
        }
        _ => return Err(Error::Invalid("not a mutation")),
    };
    let v = json!({"revision":w.revision,"changed":w.changed});
    if let Some(s) = receipt {
        s.record(&tx, &v)?
    }
    tx.commit()?;
    Ok((v, w.changed))
}
pub(super) fn run(db: &mut Store, r: &Request, runner: &EvalRunner) -> Result<(Value, bool)> {
    let filter = match &r.op {
        Op::Get { path } => path_filter(path)?,
        Op::Query { filter } => filter.clone(),
        Op::Eval {
            filter,
            write: false,
        } => {
            let tx = db.conn.unchecked_transaction()?;
            let rev = store::data_revision(&tx)?;
            let doc = read::snapshot(&tx, quotas::INPUT, usize::MAX)?;
            tx.commit()?;
            let values = runner.run(filter, &doc, Default::default())?;
            return Ok((json!({"revision":rev,"values":values}), false));
        }
        Op::Search {
            collection,
            text,
            limit,
        } => format!(
            "search({},{},{limit})",
            serde_json::to_string(collection)?,
            serde_json::to_string(text)?
        ),
        Op::Flush => return Ok((projection_queue::flush(db)?, false)),
        Op::Status => {
            return Ok((
                json!({"revision":db.revision()?,"journal":db.effective_journal_mode()}),
                false,
            ));
        }
        _ => return change(db, r, runner),
    };
    if r.idempotency_key.is_some() {
        return Err(Error::Invalid(
            "use an explicit edit operation with an idempotency key",
        ));
    }
    let q = db.query(&filter, r.expected, runner, Default::default())?;
    let dirty = matches!(r.op, Op::Query { .. })
        && q.values.is_empty()
        && q.plan == crate::ExecutionPlan::SqlPoint;
    Ok((
        json!({"revision":q.revision,"values":q.values,"plan":format!("{:?}",q.plan)}),
        dirty,
    ))
}

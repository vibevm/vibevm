//! Dispatch a complete parsed operation or evaluate an immutable snapshot.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
mod grammar;
mod lexer;
mod mutate;
mod plan;
pub(crate) mod read;
mod search;
mod select;
use crate::{Error, EvalLimits, EvalRunner, Result, Store, eval::quotas, store};
use ExecutionPlan::*;
use grammar::Ast;
#[cfg(test)]
#[test]
fn jsl2_explain_real_queries() {
    let c = rusqlite::Connection::open_in_memory().unwrap();
    c.execute_batch(include_str!("../store/schema_v1.sql"))
        .unwrap();
    for (sql, needle) in [
        (read::POINT, "(collection=? AND item_key=?)"),
        (
            select::EQUAL,
            "(collection=? AND field=? AND kind=? AND v=?)",
        ),
    ] {
        let mut stmt = c.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
        let details = stmt
            .query_map(
                rusqlite::params_from_iter(std::iter::repeat_n(0, stmt.parameter_count())),
                |r| r.get::<_, String>(3),
            )
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        assert!(
            details
                .iter()
                .any(|d| d.contains("SEARCH") && d.contains(needle)),
            "{details:?}"
        );
    }
}
pub use plan::{ExecutionPlan, QueryResult};
/// Parse a dotted or bracketed JSON path expression such as `.nodes["wt2"].branch`.
/// ```
/// assert_eq!(jsonslug::parse_path(".nodes[\"wt2\"].branch").unwrap(), vec!["nodes", "wt2", "branch"]);
/// ```
pub fn parse_path(text: &str) -> Result<Vec<String>> {
    match grammar::parse(text) {
        Some(Ast::Path(segments)) => Ok(segments),
        _ => Err(Error::Invalid("invalid path expression")),
    }
}
impl Store {
    /// Search a collection with literal FTS phrases on this connection.
    pub fn search(
        &self,
        collection: &str,
        text: &str,
        limit: usize,
    ) -> Result<Vec<serde_json::Value>> {
        search::search(
            &self.conn,
            collection,
            text,
            i64::try_from(limit).map_err(|_| Error::Invalid("invalid search limit"))?,
        )
    }
    /// Execute one expression. SQL mutations check the supplied revision, if any.
    /// ```no_run
    /// # fn example(mut db:jsonslug::Store)->Result<(),jsonslug::JsonslugError>{
    /// let r=db.query(".tasks | length",None,&jsonslug::EvalRunner::Unavailable,Default::default())?;
    /// assert_eq!(r.plan,jsonslug::ExecutionPlan::SqlCollection);Ok(()) }
    /// ```
    pub fn query(
        &mut self,
        filter: &str,
        expected: Option<u64>,
        runner: &EvalRunner,
        limits: EvalLimits,
    ) -> Result<QueryResult> {
        quotas::check_filter(filter)?;
        let ast = grammar::parse(filter);
        if let Some(Ast::Change(path, change)) = ast {
            if path.first().is_some_and(|k| k == "_projection") {
                return Err(Error::Invalid("reserved root key"));
            }
            if path.len() > 128 {
                return Err(Error::Limit("path depth"));
            }
            let write = mutate::mutate(self, &path, change, expected)?;
            return Ok(QueryResult {
                plan: SqlPoint,
                revision: write.revision,
                values: vec![],
            });
        }
        let tx = self.conn.unchecked_transaction()?;
        let revision = store::data_revision(&tx)?;
        let mut fallback = filter.to_owned();
        let fast = match ast {
            Some(Ast::Path(p)) => Some((
                if p.len() < 2 { SqlCollection } else { SqlPoint },
                vec![read::path(&tx, &p)?],
            )),
            Some(Ast::Summary(n, keys)) if read::collection(&tx, &n)? => {
                Some((SqlCollection, vec![read::summary(&tx, &n, keys)?]))
            }
            Some(Ast::Select(n, p, op, v)) => {
                fallback = select::fallback(&n, &p, op, &v)?;
                select::select(&tx, &n, &p, op, &v)?.map(|v| (SqlIndex, v))
            }
            Some(Ast::Search(n, q, max)) => Some((SqlFts, search::search(&tx, &n, &q, max)?)),
            _ => None,
        };
        let (plan, values) = if let Some(out) = fast {
            tx.commit()?;
            out
        } else {
            runner.available()?;
            let input = read::snapshot(&tx, quotas::INPUT, usize::MAX)?;
            tx.commit()?;
            (JaqEval, runner.run(&fallback, &input, limits)?)
        };
        if values.len() > quotas::COUNT
            || values
                .iter()
                .try_fold(0usize, |n, v| serde_json::to_vec(v).map(|b| n + b.len()))?
                > quotas::OUTPUT
        {
            return Err(Error::Limit("output"));
        }
        Ok(QueryResult {
            plan,
            values,
            revision,
        })
    }
}

//! Isolated evaluation and optimistic document replacement.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
mod compile;
pub(crate) mod quotas;
mod run;
mod worker;
use crate::{Error, Result, Store, WriteResult, query::read, store};
pub use quotas::EvalLimits;
use serde_json::Value;
use std::path::PathBuf;
pub use worker::run_eval_worker_stdio;
/// Explicit trust decision: never discover a helper on PATH or fall back in process.
/// ```
/// let runner=jsonslug::EvalRunner::Unavailable;
/// ```
#[derive(Debug, Clone)]
pub enum EvalRunner {
    Unavailable,
    Subprocess(PathBuf),
}
impl EvalRunner {
    pub(crate) fn available(&self) -> Result<()> {
        match self {
            Self::Subprocess(path) if path.is_absolute() => Ok(()),
            _ => Err(Error::BoundedEvalUnavailable),
        }
    }
    pub(crate) fn run(
        &self,
        filter: &str,
        input: &Value,
        limits: EvalLimits,
    ) -> Result<Vec<Value>> {
        self.available()?;
        quotas::check_filter(filter)?;
        let Self::Subprocess(path) = self else {
            return Err(Error::BoundedEvalUnavailable);
        };
        let b = serde_json::to_vec(input)?;
        if b.len() > quotas::INPUT {
            return Err(Error::Limit("snapshot"));
        }
        let out = worker::request(path, filter, &b, limits.deadline)?;
        let Value::Array(values) = store::strict_json(&out)? else {
            return Err(Error::Invalid("worker frame is not an array"));
        };
        if values.len() > quotas::COUNT {
            return Err(Error::Limit("output count"));
        }
        Ok(values)
    }
}
impl Store {
    /// Evaluate outside SQLite locks and replace the document only if its revision is unchanged.
    /// ```no_run
    /// # fn example(mut db:jsonslug::Store,runner:jsonslug::EvalRunner)->Result<(),jsonslug::JsonslugError>{
    /// db.eval_write(".ready = true",Some(0),&runner,Default::default())?; Ok(()) }
    /// ```
    pub fn eval_write(
        &mut self,
        filter: &str,
        expected: Option<u64>,
        runner: &EvalRunner,
        limits: EvalLimits,
    ) -> Result<WriteResult> {
        quotas::check_filter(filter)?;
        runner.available()?;
        let tx = self.conn.unchecked_transaction()?;
        let rev = store::data_revision(&tx)?;
        let specs = store::specs(&tx)?;
        let input = read::snapshot(&tx, quotas::INPUT, usize::MAX)?;
        tx.commit()?;
        let values = runner.run(filter, &input, limits)?;
        let [new] = values.as_slice() else {
            return Err(Error::Invalid("expected exactly one output"));
        };
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        if let Some(e) = expected
            && e != rev
        {
            return Err(Error::Conflict {
                expected: e,
                actual: store::data_revision(&tx)?,
            });
        }
        let result = store::apply(&tx, new, &specs, Some(rev))?;
        tx.commit()?;
        Ok(result)
    }
}

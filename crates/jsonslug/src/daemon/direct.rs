//! Explicit direct calls share dispatch and projection with the daemon.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use super::{Options, Request, discovery, dispatch, projection_queue};
use crate::{Error, EvalRunner, Result, Store};
pub(super) fn execute(o: &Options, r: &Request) -> Result<serde_json::Value> {
    if r.control() {
        return Err(Error::Invalid("daemon controls require daemon mode"));
    }
    let mut db = Store::open(&r.db)?;
    let runner = discovery::find(o)
        .map(EvalRunner::Subprocess)
        .unwrap_or(EvalRunner::Unavailable);
    let (v, dirty) = dispatch::run(&mut db, r, &runner)?;
    if dirty {
        let _ = projection_queue::flush(&mut db);
    }
    Ok(v)
}

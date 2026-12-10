//! A slot coalesces writes until its debounce deadline, without retaining a second handle.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use crate::{Error, ProjectionStatus, Result, Store};
use std::{
    path::Path,
    time::{Duration, Instant},
};
pub(super) fn flush(db: &mut Store) -> Result<serde_json::Value> {
    let name = Path::new(db.conn.path().ok_or(Error::Schema)?).with_extension("json");
    let name = name
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or(Error::Schema)?;
    let rev = db.revision()?;
    let (_, s) = db.project(rev, name, false);
    match s {
        ProjectionStatus::Published => {
            Ok(serde_json::json!({"revision":rev,"projection":"published"}))
        }
        _ => Err(Error::Remote(format!("shadow publication: {s:?}"))),
    }
}
pub(super) fn schedule() -> Instant {
    Instant::now() + Duration::from_millis(150)
}

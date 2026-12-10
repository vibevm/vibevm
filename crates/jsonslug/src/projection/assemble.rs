//! Capture a consistent snapshot; serialize it before taking the publication lock.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use crate::{Error, Result, Store, query::read, store};
use serde_json::json;
use std::path::{Path, PathBuf};
pub(super) struct Shadow {
    pub revision: u64,
    pub bytes: Vec<u8>,
    pub dest: PathBuf,
}
pub(super) fn destination(db: &Store, name: &str) -> Result<PathBuf> {
    let path = Path::new(db.conn.path().ok_or(Error::Schema)?);
    let file = Path::new(name);
    if file.file_name().and_then(|n| n.to_str()) != Some(name)
        || file.extension().and_then(|s| s.to_str()) != Some("json")
        || name.contains(['\\', '/', ':'])
        || path
            .file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case(name))
    {
        return Err(Error::Invalid("expected a sibling shadow filename"));
    }
    Ok(path.with_file_name(name))
}
pub(super) fn assemble(db: &Store, dest: PathBuf) -> Result<Shadow> {
    let source = Path::new(db.conn.path().ok_or(Error::Schema)?)
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or(Error::Schema)?;
    let tx = db.conn.unchecked_transaction()?;
    let revision = store::data_revision(&tx)?;
    let mut v = read::snapshot(&tx, usize::MAX, usize::MAX)?;
    tx.commit()?;
    v["_projection"] =
        json!({"engine":"jsonslug","source":source,"revision":revision,"read_only":true});
    Ok(Shadow {
        revision,
        dest,
        bytes: serde_json::to_vec_pretty(&v)?,
    })
}

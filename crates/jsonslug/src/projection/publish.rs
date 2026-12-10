//! Stage bytes before BEGIN IMMEDIATE. Every publisher checks ownership, renames and records the digest under the same lock.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use super::{ProjectionStatus, assemble::Shadow};
use crate::{Error, Result, Store, platform, store};
use rusqlite::{Connection, OptionalExtension};
use sha2::{Digest, Sha256};
use std::io::Write;
fn get(c: &Connection, k: &str) -> Result<Option<String>> {
    Ok(
        c.query_row("SELECT val FROM _meta WHERE key=?", [k], |r| r.get(0))
            .optional()?,
    )
}
pub(super) fn publish(db: &mut Store, s: Shadow, force: bool) -> Result<ProjectionStatus> {
    let name = s
        .dest
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or(Error::Schema)?;
    let parent = s.dest.parent().ok_or(Error::Schema)?;
    // Revalidate the directory chain before staging (not only before renaming).
    let source = std::path::Path::new(db.conn.path().ok_or(Error::Schema)?);
    let basename = source
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or(Error::Schema)?
        .to_owned();
    match platform::bounded(source, 0) {
        Err(Error::Invalid("input exceeds byte limit")) => (),
        Ok(_) => return Err(Error::Schema),
        Err(e) => return Err(e),
    }
    let digest = format!("{:x}", Sha256::digest(&s.bytes));
    let mut tmp = tempfile::Builder::new()
        .prefix(".jsonslug-shadow-")
        .tempfile_in(parent)?;
    tmp.write_all(&s.bytes)?;
    tmp.as_file().sync_all()?;
    let tx = db
        .conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let old = get(&tx, "projection_rev")?
        .map(|v| v.parse::<u64>())
        .transpose()
        .map_err(|_| Error::Schema)?;
    if store::data_revision(&tx)? != s.revision || old.is_some_and(|r| r > s.revision) {
        return Ok(ProjectionStatus::Stale);
    }
    let expected = get(&tx, "projection_sha256")?;
    let owned = get(&tx, "projection_name")?.as_deref() == Some(name) && expected.is_some();
    // Validate the sibling and its parents without following a reparse point, even when forced.
    let max = if force || !owned {
        0
    } else {
        get(&tx, "projection_bytes")?
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0)
            .min(256 << 20)
    };
    match platform::bounded(&s.dest, max) {
        Ok(bytes) => {
            let marked = || -> bool {
                let Ok(doc) = store::strict_json(&bytes) else {
                    return false;
                };
                let m = &doc["_projection"];
                m["engine"] == "jsonslug"
                    && m["source"] == basename
                    && m["read_only"] == true
                    && m["revision"].as_u64() == old
                    && old.is_some()
            };
            if !force
                && (!owned
                    || Some(format!("{:x}", Sha256::digest(&bytes))) != expected
                    || !marked())
            {
                return Ok(ProjectionStatus::Conflict);
            }
        }
        Err(Error::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(Error::Invalid("input exceeds byte limit")) if force => (),
        Err(Error::Invalid("input exceeds byte limit")) => return Ok(ProjectionStatus::Conflict),
        Err(e) => return Err(e),
    }
    tmp.persist(&s.dest).map_err(|e| e.error)?;
    for (k, v) in [
        ("projection_rev", s.revision.to_string()),
        ("projection_sha256", digest),
        ("projection_name", name.to_owned()),
        ("projection_bytes", s.bytes.len().to_string()),
    ] {
        tx.execute(
            "INSERT INTO _meta VALUES(?,?) ON CONFLICT(key) DO UPDATE SET val=excluded.val",
            [k, &v],
        )?;
    }
    tx.commit()?;
    Ok(ProjectionStatus::Published)
}

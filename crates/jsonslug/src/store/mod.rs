//! SQLite owns the versioned schema and all transactional state.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
mod fts;
mod import;
mod index;
mod items;
mod journal;
mod meta;
mod open;
mod transaction;
pub use journal::JournalCapability;
pub(crate) fn strict_json(bytes: &[u8]) -> crate::Result<serde_json::Value> {
    import::parse(bytes)
}
pub(crate) fn specs(c: &rusqlite::Connection) -> crate::Result<Vec<crate::CollectionSpec>> {
    Ok(items::specs(c)?.into_values().collect())
}
pub(crate) fn data_revision(c: &rusqlite::Connection) -> crate::Result<u64> {
    meta::revision(c)
}
pub(crate) fn apply(
    tx: &rusqlite::Transaction<'_>,
    value: &serde_json::Value,
    specs: &[crate::CollectionSpec],
    rev: Option<u64>,
) -> crate::Result<crate::WriteResult> {
    transaction::apply(tx, value, specs, rev)
}
/// One private SQLite connection. Each document mutation takes an immediate write transaction.
/// ```
/// # fn example() -> Result<(),Box<dyn std::error::Error>> {
/// let mut builder = tempfile::Builder::new();
/// #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; builder.permissions(std::fs::Permissions::from_mode(0o700)); }
/// let root = builder.tempdir()?;
/// let store = jsonslug::Store::open(&root.path().join("private/store.db"))?;
/// assert_eq!(store.revision()?, 0);
/// # Ok(()) } example().unwrap();
/// ```
pub struct Store {
    pub(crate) conn: rusqlite::Connection,
    journal: &'static str,
}

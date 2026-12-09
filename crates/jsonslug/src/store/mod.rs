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
    conn: rusqlite::Connection,
    journal: &'static str,
}

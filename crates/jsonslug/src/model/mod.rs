//! Document representation independent of SQLite.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
mod collection;
pub(crate) mod limits;
pub(crate) mod path;
mod revision;
pub use collection::CollectionSpec;
pub use revision::WriteResult;

#![deny(unsafe_code)]
//! Persistent editor marks, independent of session-local anchor IDs.

mod model;
mod store;

pub use model::{AnchorBias, AnchorFingerprint, DocKey, MarkId, StoredMarkKind, StoredMarkRecord};
pub use store::PersistentMarkStore;
pub use store::PersistentMarkStore as MarkStore;

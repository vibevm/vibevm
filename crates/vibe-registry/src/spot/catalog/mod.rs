//! Spot history-window scanning (`depth` + resumable cursor) and verified
//! catalog/install/lock-replay backend (`PROP-086#SPOT-WINDOW`, `#SPOT-RESOLVE`,
//! `PROP-087#WIRE-PACKAGE`).

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-WINDOW");

mod backend;
mod head_cache;
mod preview;
mod window;

pub use preview::cached_package_cover_preview;

pub use backend::{
    SpotCatalogClient, SpotFetchedPackage, SpotLockRecord, SpotMaterializedPackage,
    materialize_verified_package,
};
pub use window::{
    DEFAULT_HISTORY_DEPTH, HistoryCursor, HistoryDepth, HistoryScanStatus, HistoryWindowSnapshot,
    scan_history_window,
};

use crate::spot::accounts::SpotAccountError;
use crate::spot::peers::SpotPeerError;
use crate::spot::resolve::SpotResolveError;
use crate::spot::route::SpotRouteError;
use crate::spot::transport::TelegramError;
use crate::spot::wire::SpotWireError;

/// Secret-free errors for Spot history scanning and catalog resolution.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-WINDOW"
)]
#[derive(Debug, thiserror::Error)]
pub enum SpotCatalogError {
    #[error(
        "package `{group}/{name}@{version}` not found in Spot repository `{repo_id}` (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-RESOLVE)"
    )]
    PackageNotFound {
        repo_id: String,
        group: String,
        name: String,
        version: String,
    },
    #[error(
        "lock replay mismatch for `{group}/{name}@{version}`: expected `{expected}`, got `{actual}` (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-RESOLVE)"
    )]
    LockMismatch {
        group: String,
        name: String,
        version: String,
        expected: String,
        actual: String,
    },
    #[error(
        "Spot registry entry `{name}` is missing required `[spot]` configuration or key_ref (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-ENTRY)"
    )]
    InvalidRegistryConfig { name: String },
    #[error(
        "Spot artifact not present in verified offline cache (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-RESOLVE)"
    )]
    OfflineCacheMiss,
    #[error(
        "Spot catalog I/O error: {0} (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-WINDOW)"
    )]
    Io(String),
    #[error(transparent)]
    Account(#[from] SpotAccountError),
    #[error(transparent)]
    Peer(#[from] SpotPeerError),
    #[error(transparent)]
    Resolve(#[from] SpotResolveError),
    #[error(transparent)]
    Route(#[from] SpotRouteError),
    #[error(transparent)]
    Wire(#[from] SpotWireError),
    #[error(transparent)]
    Transport(#[from] TelegramError),
}

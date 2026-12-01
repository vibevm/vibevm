//! Shared Spot repository manager and package-buffer CRUD library operations
//! (`PROP-088#UI-REPO`, `#UI-BUFFER`, `#UI-PACKAGE`).
//!
//! Both CLI and TUI call these library operations directly — never each other —
//! guaranteeing identical `registry.toml` handling, secret hygiene, and remote outcomes.

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#UI-REPO");

mod buffer;
mod gc;
pub use gc::{
    GcPlan, OrphanKind, OrphanPost, execute_channel_gc, execute_channel_gc_with_pacing,
    plan_channel_gc, plan_channel_gc_with_options,
};
mod pkg_crud;
mod plain;
pub use plain::{
    add_plain_spot_repo_by_link, add_unencrypted_repo_by_link, create_plain_spot_repo,
    create_unencrypted_spot_repo,
};
mod import;
mod repo_ops;
pub use import::{import_spot_repo, import_spot_repo_from_source};
mod repo_view;

pub use buffer::{
    BufferRedirectPreview, BufferRowStatus, DiscoveredPackageRow, PackageBufferProjection,
    inspect_buffer_redirect, project_package_buffer,
};
pub use pkg_crud::{
    PhysicalDeleteOutcome, PhysicalMessageDeletePlan, buffer_publish_package,
    buffer_remove_from_index, buffer_update_cover, buffer_update_description,
    execute_physical_message_delete, plan_physical_message_delete,
};
pub use repo_ops::{
    DestructiveChatConfirmation, SpotRepoLocalPatch, SpotRepoSummary, SpotRoutePairStatus,
    add_existing_spot_by_link_and_key, create_and_enroll_spot_repo, delete_remote_spot_chat,
    disable_spot_on_shared_chat, forget_spot_repo_local, list_spot_repos, save_new_spot_entry,
    supported_route_pairs, update_remote_peer_metadata, update_spot_local_entry,
};
pub use repo_view::{SpotRepoFormAction, SpotRepoManagerState, SpotRepoUiNotice};

use crate::spot::accounts::SpotAccountError;
use crate::spot::catalog::SpotCatalogError;
use crate::spot::peers::SpotPeerError;
use crate::spot::publish::SpotPublishError;
use crate::spot::route::SpotRouteError;
use crate::spot::transport::TelegramError;
use crate::spot::wire::SpotWireError;

/// Secret-free errors for Spot repository and package manager operations.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#UI-REPO")]
#[derive(Debug, thiserror::Error)]
pub enum SpotManagerError {
    #[error(
        "Spot repository `{name}` not found in registry configuration (spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#UI-REPO)"
    )]
    RepoNotFound { name: String },
    #[error(
        "Spot repository `{name}` already exists in registry configuration (spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#UI-REPO)"
    )]
    RepoAlreadyExists { name: String },
    #[error(
        "remote Spot operation is forbidden in offline mode (spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#UI-PACKAGE)"
    )]
    OfflineWriteForbidden,
    #[error(
        "destructive Telegram chat deletion requires exact confirmation of peer `{expected_peer_id}` (spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#UI-REPO)"
    )]
    ConfirmationMismatch { expected_peer_id: String },
    #[error(
        "Spot route pair `{registry}/{data}` is not supported in 1.0.14 (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-ROUTE)"
    )]
    UnsupportedRoutePair {
        registry: &'static str,
        data: &'static str,
    },
    #[error(
        "registry configuration error: {0} (spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#UI-REPO)"
    )]
    RegistryConfig(String),
    #[error(transparent)]
    Account(#[from] SpotAccountError),
    #[error(transparent)]
    Peer(#[from] SpotPeerError),
    #[error(transparent)]
    Publish(#[from] SpotPublishError),
    #[error(transparent)]
    Catalog(#[from] SpotCatalogError),
    #[error(transparent)]
    Route(#[from] SpotRouteError),
    #[error(transparent)]
    Wire(#[from] SpotWireError),
    #[error(transparent)]
    Transport(#[from] TelegramError),
}

mod maintenance;
pub use maintenance::*;
mod package_ops;
pub use package_ops::*;

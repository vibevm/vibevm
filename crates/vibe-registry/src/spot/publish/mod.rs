//! Spot remote repository creation, package publication, receipt-based timeout
//! reconciliation, and two-writer divergence rebasing
//! (`PROP-086#SPOT-RIGHTS`, `#SPOT-PUBLISH`, `#SPOT-RECOVERY`, `PROP-088#UI-CREATE`).

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-PUBLISH");

mod batch;
mod batch_cleanup;
mod batch_prepare;
mod batch_types;
mod batch_upload;
pub use batch::{
    publish_batch, publish_batch_with_pacing, publish_batch_with_repo_label,
    publish_batch_with_sleeper,
};
pub use batch_types::{
    BatchItemFailure, BatchItemSuccess, BatchPublishItem, BatchPublishOutcome, BatchPublishRequest,
};
#[cfg(test)]
mod batch_tests;
mod caption;
mod create;
mod mutate;
mod rebase;
mod replace;
pub(crate) use replace::verified_message_ids;
mod receipt;
mod torrent_publish;
mod types;
pub use types::TorrentPublishTarget;

pub use create::{CreateRepoReport, CreateRepoRequest, create_spot_repo};
pub use mutate::{
    PublishOutcome, PublishPackageRequest, mutate_meta_remove_entry,
    mutate_meta_update_description, package_caption, publish_package, publish_package_formatted,
    publish_with_repo_label,
};
pub use rebase::MetaMutationReport;
pub use receipt::{CreateRepoReceipt, PublishReceipt};

use crate::spot::accounts::SpotAccountError;
use crate::spot::peers::SpotPeerError;
use crate::spot::transport::{PeerId, TelegramError};
use crate::spot::wire::SpotWireError;

/// Secret-free errors for Spot repository creation and publication.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-PUBLISH"
)]
#[derive(Debug, thiserror::Error)]
pub enum SpotPublishError {
    #[error(
        "remote Spot write operations are forbidden in offline mode (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-PUBLISH)"
    )]
    OfflineWriteForbidden,
    #[error(
        "direct 1:1 Telegram dialogs cannot host a Spot repository (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-HEAD)"
    )]
    DirectDialogUnsupported,
    #[error(
        "coordinate `{group}/{name}@{version}` already exists with different content hash (use --replace or publish a new version; spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-PUBLISH)"
    )]
    CoordinateContentConflict {
        group: String,
        name: String,
        version: String,
    },
    #[error(
        "concurrent publication conflict on `{group}/{name}@{version}` with different content hash (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-PUBLISH)"
    )]
    HeadDivergedConflict {
        group: String,
        name: String,
        version: String,
    },
    #[error(
        "package `{group}/{name}@{version}` not found in current META snapshot (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-PUBLISH)"
    )]
    EntryNotFound {
        group: String,
        name: String,
        version: String,
    },
    #[error(
        "Spot publication `{pub_id}` was sent to Telegram but NOT indexed (failed at `{failed_step}`: {reason}; spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-RECOVERY)"
    )]
    SentNotIndexed {
        pub_id: String,
        sent_part_msg_ids: Vec<u64>,
        meta_msg_ids: Vec<u64>,
        failed_step: &'static str,
        reason: String,
    },
    #[error(
        "Telegram peer `{}` was already created before failure at `{failed_step}` ({reason}); resume with the same operation id instead of creating another chat (spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#UI-CREATE)",
        peer_id.0
    )]
    CreateFailedAfterPeer {
        peer_id: PeerId,
        repo_id: String,
        key_ref: String,
        failed_step: &'static str,
        reason: String,
    },
    #[error(
        "Spot publish I/O error: {0} (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-PUBLISH)"
    )]
    Io(String),
    #[error(transparent)]
    Account(#[from] SpotAccountError),
    #[error(transparent)]
    Peer(#[from] SpotPeerError),
    #[error(transparent)]
    Wire(#[from] SpotWireError),
    #[error(transparent)]
    Transport(#[from] TelegramError),
}

pub(crate) use rebase::apply_meta_mutation_with_rebase;
pub(crate) use receipt::random_id;

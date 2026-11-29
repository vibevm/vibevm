//! Spot remote repository creation, package publication, receipt-based timeout
//! reconciliation, and two-writer divergence rebasing
//! (`PROP-078#SPOT-RIGHTS`, `#SPOT-PUBLISH`, `#SPOT-RECOVERY`, `PROP-080#UI-CREATE`).

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-078#SPOT-PUBLISH");

mod create;
mod mutate;
mod rebase;
mod receipt;

pub use create::{CreateRepoReport, CreateRepoRequest, create_spot_repo};
pub use mutate::{
    PublishOutcome, PublishPackageRequest, mutate_meta_remove_entry,
    mutate_meta_update_description, publish_package,
};
pub use rebase::MetaMutationReport;
pub use receipt::{CreateRepoReceipt, PublishReceipt};

use crate::spot::accounts::SpotAccountError;
use crate::spot::peers::SpotPeerError;
use crate::spot::transport::{PeerId, TelegramError};
use crate::spot::wire::SpotWireError;

/// Secret-free errors for Spot repository creation and publication.
#[derive(Debug, thiserror::Error)]
pub enum SpotPublishError {
    #[error("remote Spot write operations are forbidden in offline mode")]
    OfflineWriteForbidden,
    #[error("direct 1:1 Telegram dialogs cannot host a Spot repository")]
    DirectDialogUnsupported,
    #[error(
        "coordinate `{group}/{name}@{version}` already exists with different content hash (publish a new version instead)"
    )]
    CoordinateContentConflict {
        group: String,
        name: String,
        version: String,
    },
    #[error(
        "concurrent publication conflict on `{group}/{name}@{version}` with different content hash"
    )]
    HeadDivergedConflict {
        group: String,
        name: String,
        version: String,
    },
    #[error("package `{group}/{name}@{version}` not found in current META snapshot")]
    EntryNotFound {
        group: String,
        name: String,
        version: String,
    },
    #[error(
        "Spot publication `{pub_id}` was sent to Telegram but NOT indexed (failed at `{failed_step}`: {reason})"
    )]
    SentNotIndexed {
        pub_id: String,
        sent_part_msg_ids: Vec<u64>,
        meta_msg_ids: Vec<u64>,
        failed_step: &'static str,
        reason: String,
    },
    #[error(
        "Telegram peer `{}` was already created before failure at `{failed_step}` ({reason}); resume with the same operation id instead of creating another chat",
        peer_id.0
    )]
    CreateFailedAfterPeer {
        peer_id: PeerId,
        repo_id: String,
        key_ref: String,
        failed_step: &'static str,
        reason: String,
    },
    #[error("Spot publish I/O error: {0}")]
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

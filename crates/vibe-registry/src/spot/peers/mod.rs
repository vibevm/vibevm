//! Telegram peer connection, invite-consent handling, and portable two-reader
//! META head resolution (`PROP-078#SPOT-HEAD`, `PROP-079#WIRE-INDEX`, `PROP-080#UI-CREATE`).

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-078#SPOT-HEAD");

mod head;
mod join;
mod pointer;

pub use head::{
    CachedHead, HeadResolution, VerifiedHead, fetch_publication_parts, resolve_head,
    resolve_head_with_stale_fallback,
};
pub use join::{
    JoinConsentPrompt, PeerConnectOptions, PeerConnectOutcome, TelegramTarget, connect_peer,
    parse_telegram_target,
};
pub use pointer::{SpotHeadPointer, parse_head_pointer, splice_head_pointer, strip_head_pointer};

use crate::spot::accounts::SpotAccountError;
use crate::spot::route::SpotRouteError;
use crate::spot::transport::{PeerId, PeerKind, TelegramError};
use crate::spot::wire::SpotWireError;

/// Secret-free errors for peer connection and head resolution.
#[derive(Debug, thiserror::Error)]
pub enum SpotPeerError {
    #[error("direct 1:1 Telegram dialogs are not supported as Spot repositories")]
    DirectDialogUnsupported,
    #[error("invalid or unsupported Telegram target URL")]
    InvalidTelegramTarget,
    #[error(
        "resolved Telegram peer `{observed_peer_id}` differs from enrolled peer `{expected_peer_id}`; explicit re-confirmation required"
    )]
    PeerChangedConfirmationRequired {
        expected_peer_id: String,
        observed_peer_id: String,
    },
    #[error("joining Telegram {kind:?} `{title}` requires interactive user consent")]
    InviteNeedsConsent { title: String, kind: PeerKind },
    #[error("Telegram invite link is expired or revoked")]
    InviteExpiredOrRevoked,
    #[error("Telegram join request is pending administrator approval")]
    InvitePendingApproval,
    #[error("Telegram peer join cancelled by user")]
    JoinCancelled,
    #[error("prior chat history is not accessible to this newly joined account")]
    PriorHistoryUnavailable,
    #[error("Spot head pointer is missing from Telegram chat description")]
    HeadPointerMissing,
    #[error("Spot head pointer in Telegram chat description is malformed or unsupported")]
    HeadPointerMalformed,
    #[error("Telegram chat description contains multiple conflicting Spot head pointers")]
    HeadPointerAmbiguous,
    #[error("Spot head pointer in Telegram chat description references a foreign peer")]
    HeadPointerForeignPeer,
    #[error("referenced Spot META head document was not found in accessible chat history")]
    HeadDocumentNotFound,
    #[error("authenticated Spot META digest does not match description head pointer")]
    HeadDigestMismatch,
    #[error(
        "Spot META rollback detected (observed generation {observed_generation} < known {known_generation})"
    )]
    HeadRollbackDetected {
        known_generation: u64,
        observed_generation: u64,
    },
    #[error("updated chat description exceeds Telegram limit ({actual} > {limit} characters)")]
    AboutLimitExceeded { limit: usize, actual: usize },
    #[error("Spot head not available in offline verified cache for this account and peer")]
    OfflineCacheMiss,
    #[error(transparent)]
    Wire(#[from] SpotWireError),
    #[error(transparent)]
    Account(#[from] SpotAccountError),
    #[error(transparent)]
    Route(#[from] SpotRouteError),
    #[error(transparent)]
    Transport(#[from] TelegramError),
}

pub(crate) fn ensure_enrolled_peer(
    observed: &PeerId,
    expected: Option<&PeerId>,
) -> Result<(), SpotPeerError> {
    if let Some(exp) = expected
        && exp != observed
    {
        return Err(SpotPeerError::PeerChangedConfirmationRequired {
            expected_peer_id: exp.0.clone(),
            observed_peer_id: observed.0.clone(),
        });
    }
    Ok(())
}

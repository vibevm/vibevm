//! Spot document-kind classification and typed redirect-chain resolution
//! (`PROP-079#WIRE-KIND`, `#WIRE-REDIRECT`, `#WIRE-WALK`).

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-079#WIRE-REDIRECT");

mod kind;
mod redirect;

pub use kind::{
    DecodedSpotMessage, decode_and_classify_publication, parse_caption_kind_hint, scan_message_png,
};
pub use redirect::{
    AllowAllRedirectPolicy, RedirectSourcePolicy, ResolvedSpotPackage, SameRepoTelegramHandler,
    SpotRedirectDispatcher, SpotTargetHandler, TargetFetchOutcome, TargetFetchRequest, WalkBudgets,
};

use vibe_core::spot::SpotTransportKind;

use crate::spot::peers::SpotPeerError;
use crate::spot::transport::TelegramError;
use crate::spot::wire::{SpotDocumentKind, SpotWireError};

/// Secret-free errors for Spot kind decoding and typed redirect chain walks.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-079#WIRE-REDIRECT"
)]
#[derive(Debug, thiserror::Error)]
pub enum SpotResolveError {
    #[error(
        "Spot document kind conflict: declared hint `{declared_hint}` disagrees with authenticated inner kind `{actual_inner}` (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-079#WIRE-KIND)"
    )]
    KindConflict {
        declared_hint: &'static str,
        actual_inner: &'static str,
    },
    #[error(
        "Spot META/index document cannot be installed in a package slot (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-079#WIRE-KIND)"
    )]
    MetaInPackageSlot,
    #[error(
        "unsupported Spot redirect target type `{target_type:?}` at hop {hop} (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-079#WIRE-REDIRECT)"
    )]
    UnsupportedTargetType {
        target_type: SpotTransportKind,
        hop: usize,
    },
    #[error(
        "redirect cycle detected at hop {hop} targeting `{canonical_target}` (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-079#WIRE-WALK)"
    )]
    CycleDetected {
        canonical_target: String,
        hop: usize,
    },
    #[error(
        "redirect chain exceeded maximum hop limit ({max_hops}; spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-079#WIRE-WALK)"
    )]
    HopLimitExceeded { max_hops: usize },
    #[error(
        "redirect chain exceeded total download byte budget ({downloaded_bytes} > {max_bytes}; spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-079#WIRE-WALK)"
    )]
    ByteBudgetExceeded {
        downloaded_bytes: usize,
        max_bytes: usize,
    },
    #[error(
        "redirect chain exceeded total time budget ({elapsed_ms}ms > {max_ms}ms; spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-079#WIRE-WALK)"
    )]
    TimeBudgetExceeded { elapsed_ms: u64, max_ms: u64 },
    #[error(
        "source policy denied redirect target at hop {hop}: {reason} (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-079#WIRE-WALK)"
    )]
    SourcePolicyDenied { hop: usize, reason: String },
    #[error(
        "authenticated document digest mismatch at hop {hop} (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-079#WIRE-WALK)"
    )]
    DocDigestMismatch { hop: usize },
    #[error(
        "final package content digest mismatch at hop {hop} (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-079#WIRE-WALK)"
    )]
    ContentDigestMismatch { hop: usize },
    #[error(
        "redirect target at hop {hop} requires network access forbidden in offline mode (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-079#WIRE-WALK)"
    )]
    OfflineNetworkForbidden { hop: usize },
    #[error(
        "redirect target at hop {hop} is outside the enrolled repository boundary (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-079#WIRE-WALK)"
    )]
    ForeignTargetBoundary { hop: usize },
    #[error(
        "missing required Spot publication parts for `{pub_id}` (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-079#WIRE-PACKAGE)"
    )]
    MissingParts { pub_id: String },
    #[error(transparent)]
    Wire(#[from] SpotWireError),
    #[error(transparent)]
    Peer(#[from] SpotPeerError),
    #[error(transparent)]
    Transport(#[from] TelegramError),
}

pub(crate) fn entry_kind_to_doc_kind(kind: crate::spot::wire::SpotEntryKind) -> SpotDocumentKind {
    match kind {
        crate::spot::wire::SpotEntryKind::Package => SpotDocumentKind::Package,
        crate::spot::wire::SpotEntryKind::Redirect => SpotDocumentKind::Redirect,
    }
}

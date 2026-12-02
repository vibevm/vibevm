//! Authenticated Spot document-kind classification (`PROP-087#WIRE-KIND`).
//!
//! Telegram captions and META rows are discovery hints only; the authenticated
//! inner `SpotDocumentKind` is authoritative, and any disagreement is a hard error.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-087#WIRE-KIND");

use crate::spot::wire::{
    DecodedPartSummary, SpotDocumentKind, SpotEntryKind, SpotMetaSnapshot, SpotProtection,
    SpotRedirectPayload, decode_document_parts, inspect_png_header,
};

use super::{SpotResolveError, entry_kind_to_doc_kind};

/// Fully authenticated, kind-classified Spot publication.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodedSpotMessage {
    Meta {
        pub_id: String,
        doc_sha256: String,
        snapshot: SpotMetaSnapshot,
    },
    Package {
        pub_id: String,
        doc_sha256: String,
        archive_bytes: Vec<u8>,
    },
    Redirect {
        pub_id: String,
        doc_sha256: String,
        payload: SpotRedirectPayload,
    },
}

impl DecodedSpotMessage {
    pub const fn kind(&self) -> SpotDocumentKind {
        match self {
            Self::Meta { .. } => SpotDocumentKind::Meta,
            Self::Package { .. } => SpotDocumentKind::Package,
            Self::Redirect { .. } => SpotDocumentKind::Redirect,
        }
    }

    pub fn pub_id(&self) -> &str {
        match self {
            Self::Meta { pub_id, .. }
            | Self::Package { pub_id, .. }
            | Self::Redirect { pub_id, .. } => pub_id,
        }
    }

    pub fn doc_sha256(&self) -> &str {
        match self {
            Self::Meta { doc_sha256, .. }
            | Self::Package { doc_sha256, .. }
            | Self::Redirect { doc_sha256, .. } => doc_sha256,
        }
    }
}

/// Parse an optional discovery hint (`spot:meta`, `spot:package`, `spot:redirect`) from a
/// Telegram message caption. Arbitrary text returns `None` and never classifies a message.
pub fn parse_caption_kind_hint(caption: &str) -> Option<SpotDocumentKind> {
    for token in caption.split_whitespace() {
        match token.trim_matches(|c: char| matches!(c, '[' | ']' | '(' | ')' | ',' | ';')) {
            "spot:meta" => return Some(SpotDocumentKind::Meta),
            "spot:package" => return Some(SpotDocumentKind::Package),
            "spot:redirect" => return Some(SpotDocumentKind::Redirect),
            _ => {}
        }
    }
    None
}

/// Non-failing header probe for chat scanning: unrelated PNGs or images without a valid
/// `vbSp` chunk return `None` instead of failing the scan.
pub fn scan_message_png(png_bytes: &[u8]) -> Option<DecodedPartSummary> {
    inspect_png_header(png_bytes).ok()
}

/// Authenticate PNG parts and classify strictly by the authenticated inner kind.
///
/// Enforces:
/// - Caption hint disagreement with inner kind -> `KindConflict` (never silently reinterprets);
/// - Index row kind disagreement with inner kind -> `KindConflict`;
/// - `require_installable == true` with inner `Meta` -> `MetaInPackageSlot`;
/// - Unrelated/missing `vbSp` PNG -> hard `SpotWireError::MissingPayloadChunk`.
pub fn decode_and_classify_publication(
    png_parts: &[&[u8]],
    key: impl Into<SpotProtection>,
    expected_repo_id: &str,
    expected_pub_id: Option<&str>,
    caption_hint: Option<SpotDocumentKind>,
    index_hint: Option<SpotEntryKind>,
    require_installable: bool,
) -> Result<DecodedSpotMessage, SpotResolveError> {
    let decoded = decode_document_parts(
        png_parts,
        key,
        Some(expected_repo_id),
        expected_pub_id,
        None,
    )?;

    if let Some(hint) = caption_hint
        && hint != decoded.kind
    {
        return Err(SpotResolveError::KindConflict {
            declared_hint: hint.as_str(),
            actual_inner: decoded.kind.as_str(),
        });
    }

    if let Some(idx_kind) = index_hint {
        let expected_doc_kind = entry_kind_to_doc_kind(idx_kind);
        if expected_doc_kind != decoded.kind {
            if require_installable && decoded.kind == SpotDocumentKind::Meta {
                return Err(SpotResolveError::MetaInPackageSlot);
            }
            return Err(SpotResolveError::KindConflict {
                declared_hint: expected_doc_kind.as_str(),
                actual_inner: decoded.kind.as_str(),
            });
        }
    }

    if require_installable && decoded.kind == SpotDocumentKind::Meta {
        return Err(SpotResolveError::MetaInPackageSlot);
    }

    match decoded.kind {
        SpotDocumentKind::Meta => {
            let snapshot =
                SpotMetaSnapshot::from_json_bytes(&decoded.plaintext, Some(expected_repo_id))?;
            Ok(DecodedSpotMessage::Meta {
                pub_id: decoded.pub_id,
                doc_sha256: decoded.doc_sha256,
                snapshot,
            })
        }
        SpotDocumentKind::Package => Ok(DecodedSpotMessage::Package {
            pub_id: decoded.pub_id,
            doc_sha256: decoded.doc_sha256,
            archive_bytes: decoded.plaintext,
        }),
        SpotDocumentKind::Redirect => {
            let payload = SpotRedirectPayload::from_json_bytes(&decoded.plaintext)?;
            Ok(DecodedSpotMessage::Redirect {
                pub_id: decoded.pub_id,
                doc_sha256: decoded.doc_sha256,
                payload,
            })
        }
    }
}

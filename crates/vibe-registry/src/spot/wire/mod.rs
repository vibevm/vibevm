//! Frozen v1 Spot wire container, covers, payloads, and staged archive checks
//! (`PROP-087#WIRE-FREEZE`, `#WIRE-PNG`, `#WIRE-PROTECTION`, `#WIRE-PACKAGE`).

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-087#WIRE-FREEZE");

mod archive;
mod filename;
pub mod image_convert;
pub(crate) use filename::part_filename;
pub use filename::validate_spot_filename;
pub use image_convert::{make_telegram_thumbnail_jpeg, normalize_cover_to_png, read_cover_image};
pub mod raw;
pub use raw::{
    decode_raw_meta, encode_raw_meta, extract_and_verify_raw_archive, pack_package_dir_zip,
};
/// Human-facing label only; readers identify META by its verified document.
pub const META_CAPTION: &str = "Vibe repository index";
pub(crate) use archive::pack_for_publication;
mod cover;
pub(crate) mod envelope;
mod font;
mod parts;
mod payload;
pub mod preview;
pub use preview::{PreviewRgba, decode_preview_file, decode_preview_rgba};

pub use archive::{
    VerifiedPackageStage, canonical_package_content_sha256, extract_verified_package,
    extract_verified_zip_package, pack_package_dir,
};
pub use cover::{CoverSpec, DEFAULT_COVER_SIZE, render_default_cover, validate_custom_png};
pub use envelope::{
    PNG_SIGNATURE, VBSP_CHUNK_TYPE, VBSP_MAGIC, VBSP_SUITE_CHACHA20_POLY1305, VBSP_SUITE_PLAIN,
    VBSP_VERSION_1, VbspHeader, doc_sha256, extract_vbsp_chunk, inject_vbsp_chunk,
    parse_vbsp_header,
};
pub use parts::{
    DecodedDocument, DecodedPartSummary, EncodeOptions, decode_document_parts,
    encode_document_parts, encode_document_parts_with_nonces, inspect_png_header,
};
pub use payload::{
    SPOT_META_PROTOCOL, SPOT_REDIRECT_PROTOCOL, SpotEntryKind, SpotMetaEntry, SpotMetaSnapshot,
    SpotRedirectPayload,
};

use std::fmt;

pub const MAX_COVER_WIDTH: u32 = 4096;
pub const MAX_COVER_HEIGHT: u32 = 4096;
pub const MAX_PART_PNG_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_PARTS_PER_PUBLICATION: usize = 256;
pub const MAX_ENCRYPTED_TOTAL_BYTES: usize = 256 * 1024 * 1024;
pub const MAX_EXPANDED_ARCHIVE_BYTES: u64 = 512 * 1024 * 1024;
pub const MAX_ARCHIVE_ENTRIES: usize = 100_000;
pub const MAX_ARCHIVE_MEMBER_BYTES: u64 = 64 * 1024 * 1024;

/// 32-byte symmetric repository decryption key; formatting never reveals bytes.
#[derive(Clone, PartialEq, Eq)]
pub struct SpotKey([u8; 32]);

/// Expected protection selected by local enrollment, never by a received header.
#[derive(Clone, Debug)]
pub enum SpotProtection {
    Encrypted(SpotKey),
    Plain,
    Raw,
}
impl SpotProtection {
    pub fn is_raw(&self) -> bool {
        matches!(self, Self::Raw)
    }
    pub fn is_plain(&self) -> bool {
        matches!(self, Self::Plain)
    }
    pub(crate) fn suite(&self) -> Result<u8, SpotWireError> {
        match self {
            Self::Encrypted(_) => Ok(VBSP_SUITE_CHACHA20_POLY1305),
            Self::Plain => Ok(VBSP_SUITE_PLAIN),
            Self::Raw => Err(SpotWireError::InvalidEnvelope(
                "raw carrier has no PNG suite",
            )),
        }
    }
}
impl From<&SpotKey> for SpotProtection {
    fn from(key: &SpotKey) -> Self {
        Self::Encrypted(key.clone())
    }
}
impl From<&SpotProtection> for SpotProtection {
    fn from(p: &SpotProtection) -> Self {
        p.clone()
    }
}

impl SpotKey {
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    pub fn from_base64(raw: &str) -> Result<Self, SpotWireError> {
        use base64::{Engine as _, engine::general_purpose::STANDARD};
        let bytes = STANDARD
            .decode(raw.trim())
            .map_err(|_| SpotWireError::InvalidKey)?;
        let arr: [u8; 32] = bytes.try_into().map_err(|_| SpotWireError::InvalidKey)?;
        Ok(Self(arr))
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl fmt::Debug for SpotKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SpotKey([REDACTED])")
    }
}

impl fmt::Display for SpotKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

/// Authenticated document discriminant (`PROP-087#WIRE-KIND`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum SpotDocumentKind {
    Meta = 1,
    Package = 2,
    Redirect = 3,
}

impl SpotDocumentKind {
    pub fn from_u8(raw: u8) -> Result<Self, SpotWireError> {
        match raw {
            1 => Ok(Self::Meta),
            2 => Ok(Self::Package),
            3 => Ok(Self::Redirect),
            other => Err(SpotWireError::UnsupportedKind(other)),
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Meta => "meta",
            Self::Package => "package",
            Self::Redirect => "redirect",
        }
    }
}

/// Redacted, secret-free errors across Spot PNG wire operations.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-087#WIRE-PNG"
)]
#[derive(Debug, thiserror::Error)]
pub enum SpotWireError {
    #[error(
        "invalid Spot decryption key (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-087#WIRE-PROTECTION)"
    )]
    InvalidKey,
    #[error(
        "invalid PNG container: {0} (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-087#WIRE-PNG)"
    )]
    InvalidPng(&'static str),
    #[error(
        "PNG cover exceeds dimension or byte limits (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-087#WIRE-PNG)"
    )]
    CoverLimitExceeded,
    #[error(
        "missing Spot payload chunk in PNG (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-087#WIRE-PNG)"
    )]
    MissingPayloadChunk,
    #[error(
        "duplicate Spot payload chunk in PNG (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-087#WIRE-PNG)"
    )]
    DuplicatePayloadChunk,
    #[error(
        "invalid PNG chunk CRC-32 (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-087#WIRE-PNG)"
    )]
    InvalidChunkCrc,
    #[error(
        "invalid Spot envelope: {0} (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-087#WIRE-PROTECTION)"
    )]
    InvalidEnvelope(&'static str),
    #[error(
        "unsupported Spot wire version {0} (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-087#WIRE-PROTECTION)"
    )]
    UnsupportedVersion(u8),
    #[error(
        "unsupported Spot crypto suite {0} (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-087#WIRE-PROTECTION)"
    )]
    UnsupportedSuite(u8),
    #[error(
        "unsupported Spot document kind {0} (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-087#WIRE-KIND)"
    )]
    UnsupportedKind(u8),
    #[error(
        "unsupported required Spot wire flags 0x{0:02x} (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-087#WIRE-PROTECTION)"
    )]
    UnsupportedFlags(u8),
    #[error(
        "Spot authentication failed (wrong key or tampered bytes; spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-087#WIRE-PROTECTION)"
    )]
    AuthenticationFailed,
    #[error(
        "Spot multipart inconsistency: {0} (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-087#WIRE-PACKAGE)"
    )]
    Multipart(&'static str),
    #[error(
        "Spot wire budget exceeded: {0} (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-087#WIRE-PNG)"
    )]
    LimitExceeded(&'static str),
    #[error(
        "invalid Spot payload: {0} (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-087#WIRE-INDEX)"
    )]
    InvalidPayload(&'static str),
    #[error(
        "unsafe or invalid Spot package archive: {0} (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-087#WIRE-PACKAGE)"
    )]
    UnsafeArchive(String),
    #[error(
        "Spot digest mismatch: {0} (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-087#WIRE-PACKAGE)"
    )]
    DigestMismatch(&'static str),
    #[error(
        "Spot coordinate mismatch in package manifest (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-087#WIRE-PACKAGE)"
    )]
    CoordinateMismatch,
    #[error(
        "Spot I/O error: {0} (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-087#WIRE-PNG)"
    )]
    Io(#[from] std::io::Error),
}

pub(crate) fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

pub(crate) fn is_hex_sha256(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

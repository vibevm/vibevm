//! Multipart Spot document splitting and authenticated reassembly
//! (`PROP-087#WIRE-PROTECTION`).
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-087#WIRE-PROTECTION");

use std::collections::BTreeMap;

use super::cover::{CoverSpec, build_cover_png};
use super::envelope::{
    NONCE_LEN, VbspHeader, doc_sha256, extract_vbsp_chunk, inject_vbsp_chunk, open_vbsp_chunk,
    parse_vbsp_header, seal_vbsp_chunk,
};
use super::{
    MAX_ENCRYPTED_TOTAL_BYTES, MAX_PART_PNG_BYTES, MAX_PARTS_PER_PUBLICATION, SpotDocumentKind,
    SpotProtection, SpotWireError, is_valid_id,
};

/// Options for encoding a Spot document into one or more standalone PNG parts.
#[derive(Debug, Clone)]
pub struct EncodeOptions {
    pub repo_id: String,
    pub pub_id: String,
    pub kind: SpotDocumentKind,
    /// Maximum plaintext bytes placed into each PNG part.
    pub max_chunk_plaintext: usize,
    pub cover: CoverSpec,
}

/// Verified, reassembled Spot document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedDocument {
    pub repo_id: String,
    pub pub_id: String,
    pub kind: SpotDocumentKind,
    pub part_count: u16,
    pub doc_sha256: String,
    pub plaintext: Vec<u8>,
}

/// Unauthenticated structural summary extracted from one PNG part before decryption.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedPartSummary {
    pub header: VbspHeader,
    pub vbsp_len: usize,
}

/// Inspect the PNG `vbSp` framing and header without decrypting (for chat scanning/grouping).
pub fn inspect_png_header(png_bytes: &[u8]) -> Result<DecodedPartSummary, SpotWireError> {
    let chunk = extract_vbsp_chunk(png_bytes)?;
    let (header, _) = parse_vbsp_header(&chunk)?;
    Ok(DecodedPartSummary {
        header,
        vbsp_len: chunk.len(),
    })
}

/// Encode plaintext into one or more standalone authenticated PNG documents using CSPRNG nonces.
pub fn encode_document_parts(
    options: &EncodeOptions,
    key: impl Into<SpotProtection>,
    plaintext: &[u8],
) -> Result<(Vec<Vec<u8>>, String), SpotWireError> {
    let key = key.into();
    let slices = split_plaintext(options, plaintext)?;
    let mut nonces = Vec::with_capacity(slices.len());
    for _ in 0..slices.len() {
        let mut nonce = [0u8; NONCE_LEN];
        if matches!(key, SpotProtection::Encrypted(_)) {
            getrandom::fill(&mut nonce)
                .map_err(|_| SpotWireError::InvalidEnvelope("CSPRNG nonce generation failed"))?;
        }
        nonces.push(nonce);
    }
    encode_parts_inner(options, &key, &slices, &nonces)
}

/// Deterministic-nonce encoder intended for synthetic interoperability vectors and unit tests.
pub fn encode_document_parts_with_nonces(
    options: &EncodeOptions,
    key: impl Into<SpotProtection>,
    plaintext: &[u8],
    nonces: &[[u8; NONCE_LEN]],
) -> Result<(Vec<Vec<u8>>, String), SpotWireError> {
    let key = key.into();
    let slices = split_plaintext(options, plaintext)?;
    if nonces.len() != slices.len() {
        return Err(SpotWireError::InvalidEnvelope(
            "nonce count must match part count",
        ));
    }
    encode_parts_inner(options, &key, &slices, nonces)
}

fn split_plaintext<'a>(
    options: &EncodeOptions,
    plaintext: &'a [u8],
) -> Result<Vec<&'a [u8]>, SpotWireError> {
    if !is_valid_id(&options.repo_id) || !is_valid_id(&options.pub_id) {
        return Err(SpotWireError::InvalidEnvelope("invalid repo_id or pub_id"));
    }
    if options.max_chunk_plaintext == 0 {
        return Err(SpotWireError::InvalidEnvelope(
            "max_chunk_plaintext must be > 0",
        ));
    }
    if plaintext.len() > MAX_ENCRYPTED_TOTAL_BYTES {
        return Err(SpotWireError::LimitExceeded(
            "plaintext exceeds encrypted budget",
        ));
    }
    let slices: Vec<&[u8]> = if plaintext.is_empty() {
        vec![&[]]
    } else {
        plaintext.chunks(options.max_chunk_plaintext).collect()
    };
    if slices.len() > MAX_PARTS_PER_PUBLICATION {
        return Err(SpotWireError::LimitExceeded(
            "too many parts for one publication",
        ));
    }
    Ok(slices)
}

fn encode_parts_inner(
    options: &EncodeOptions,
    key: &SpotProtection,
    slices: &[&[u8]],
    nonces: &[[u8; NONCE_LEN]],
) -> Result<(Vec<Vec<u8>>, String), SpotWireError> {
    let cover_png = build_cover_png(&options.cover)?;
    let part_count = u16::try_from(slices.len())
        .map_err(|_| SpotWireError::LimitExceeded("part_count overflow"))?;
    let mut pngs = Vec::with_capacity(slices.len());
    let mut vbsp_chunks = Vec::with_capacity(slices.len());
    let mut total_encrypted = 0usize;
    for (idx, (plain, nonce)) in slices.iter().zip(nonces.iter()).enumerate() {
        let part_index =
            u16::try_from(idx).map_err(|_| SpotWireError::LimitExceeded("part_index overflow"))?;
        let header = VbspHeader {
            version: super::VBSP_VERSION_1,
            suite: key.suite()?,
            kind: options.kind,
            flags: 0,
            part_index,
            part_count,
            repo_id: options.repo_id.clone(),
            pub_id: options.pub_id.clone(),
        };
        let vbsp = seal_vbsp_chunk(&header, key, *nonce, plain)?;
        total_encrypted =
            total_encrypted
                .checked_add(vbsp.len())
                .ok_or(SpotWireError::LimitExceeded(
                    "encrypted byte total overflow",
                ))?;
        if total_encrypted > MAX_ENCRYPTED_TOTAL_BYTES {
            return Err(SpotWireError::LimitExceeded(
                "encrypted total exceeds 256 MiB",
            ));
        }
        let png = inject_vbsp_chunk(&cover_png, &vbsp)?;
        if png.len() > MAX_PART_PNG_BYTES {
            return Err(SpotWireError::LimitExceeded("part PNG exceeds 16 MiB"));
        }
        vbsp_chunks.push(vbsp);
        pngs.push(png);
    }
    let refs: Vec<&[u8]> = vbsp_chunks.iter().map(Vec::as_slice).collect();
    let digest = doc_sha256(&refs);
    Ok((pngs, digest))
}

/// Authenticate and reassemble all PNG parts of one publication (order-independent).
///
/// Identical duplicate parts are harmlessly deduplicated. Missing parts, conflicting
/// duplicates, mixed `pub_id`/`repo_id`/`kind`, wrong key, or failed authentication
/// fail closed without returning partial plaintext.
pub fn decode_document_parts(
    png_parts: &[&[u8]],
    key: impl Into<SpotProtection>,
    expected_repo_id: Option<&str>,
    expected_pub_id: Option<&str>,
    expected_kind: Option<SpotDocumentKind>,
) -> Result<DecodedDocument, SpotWireError> {
    let key = key.into();
    if png_parts.is_empty() {
        return Err(SpotWireError::Multipart("no parts provided"));
    }
    let mut by_index: BTreeMap<u16, (Vec<u8>, Vec<u8>)> = BTreeMap::new();
    let mut anchor: Option<(String, String, SpotDocumentKind, u16)> = None;
    let mut total_encrypted = 0usize;

    for raw_png in png_parts {
        let vbsp = extract_vbsp_chunk(raw_png)?;
        let (header, plain) = open_vbsp_chunk(&vbsp, &key)?;
        if let Some(want_repo) = expected_repo_id
            && header.repo_id != want_repo
        {
            return Err(SpotWireError::Multipart("part belongs to foreign repo_id"));
        }
        if let Some(want_pub) = expected_pub_id
            && header.pub_id != want_pub
        {
            return Err(SpotWireError::Multipart("part belongs to different pub_id"));
        }
        if let Some(want_kind) = expected_kind
            && header.kind != want_kind
        {
            return Err(SpotWireError::Multipart(
                "part kind disagrees with expected kind",
            ));
        }
        match &anchor {
            None => {
                anchor = Some((
                    header.repo_id.clone(),
                    header.pub_id.clone(),
                    header.kind,
                    header.part_count,
                ));
            }
            Some((r, p, k, count)) => {
                if *r != header.repo_id
                    || *p != header.pub_id
                    || *k != header.kind
                    || *count != header.part_count
                {
                    return Err(SpotWireError::Multipart(
                        "parts disagree on repo_id, pub_id, kind, or part_count",
                    ));
                }
            }
        }
        if let Some((existing_vbsp, _)) = by_index.get(&header.part_index) {
            if existing_vbsp == &vbsp {
                continue;
            }
            return Err(SpotWireError::Multipart("conflicting duplicate part bytes"));
        }
        total_encrypted =
            total_encrypted
                .checked_add(vbsp.len())
                .ok_or(SpotWireError::LimitExceeded(
                    "encrypted byte total overflow",
                ))?;
        if total_encrypted > MAX_ENCRYPTED_TOTAL_BYTES {
            return Err(SpotWireError::LimitExceeded(
                "encrypted total exceeds 256 MiB",
            ));
        }
        by_index.insert(header.part_index, (vbsp, plain));
    }

    let (repo_id, pub_id, kind, part_count) =
        anchor.ok_or(SpotWireError::Multipart("no valid parts found"))?;
    if by_index.len() != usize::from(part_count) {
        return Err(SpotWireError::Multipart(
            "missing one or more publication parts",
        ));
    }
    let mut plaintext = Vec::new();
    let mut ordered_vbsp: Vec<&[u8]> = Vec::with_capacity(usize::from(part_count));
    for idx in 0..part_count {
        let (vbsp, plain) = by_index
            .get(&idx)
            .ok_or(SpotWireError::Multipart("missing indexed part"))?;
        ordered_vbsp.push(vbsp.as_slice());
        plaintext.extend_from_slice(plain);
    }
    let digest = doc_sha256(&ordered_vbsp);
    Ok(DecodedDocument {
        repo_id,
        pub_id,
        kind,
        part_count,
        doc_sha256: digest,
        plaintext,
    })
}

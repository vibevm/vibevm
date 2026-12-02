//! PNG `vbSp` chunk framing and `VBSP` v1 ChaCha20-Poly1305 AEAD envelope.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-087#WIRE-PROTECTION");

use ring::aead::{Aad, CHACHA20_POLY1305, LessSafeKey, Nonce, UnboundKey};
use sha2::{Digest, Sha256};

use super::{
    MAX_PART_PNG_BYTES, MAX_PARTS_PER_PUBLICATION, SpotDocumentKind, SpotProtection, SpotWireError,
    is_valid_id,
};

pub const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
pub const VBSP_CHUNK_TYPE: [u8; 4] = *b"vbSp";
pub const VBSP_MAGIC: [u8; 4] = *b"VBSP";
pub const VBSP_VERSION_1: u8 = 1;
pub const VBSP_SUITE_PLAIN: u8 = 0;
pub const VBSP_SUITE_CHACHA20_POLY1305: u8 = 1;
pub const NONCE_LEN: usize = 12;
pub const TAG_LEN: usize = 16;

/// Parsed authenticated header of one `vbSp` chunk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VbspHeader {
    pub version: u8,
    pub suite: u8,
    pub kind: SpotDocumentKind,
    pub flags: u8,
    pub part_index: u16,
    pub part_count: u16,
    pub repo_id: String,
    pub pub_id: String,
}

impl VbspHeader {
    pub fn validate(&self) -> Result<(), SpotWireError> {
        if self.version != VBSP_VERSION_1 {
            return Err(SpotWireError::UnsupportedVersion(self.version));
        }
        if !matches!(self.suite, VBSP_SUITE_PLAIN | VBSP_SUITE_CHACHA20_POLY1305) {
            return Err(SpotWireError::UnsupportedSuite(self.suite));
        }
        if self.flags != 0 {
            return Err(SpotWireError::UnsupportedFlags(self.flags));
        }
        if self.part_count == 0
            || usize::from(self.part_count) > MAX_PARTS_PER_PUBLICATION
            || self.part_index >= self.part_count
        {
            return Err(SpotWireError::InvalidEnvelope(
                "invalid part index or count",
            ));
        }
        if !is_valid_id(&self.repo_id) || !is_valid_id(&self.pub_id) {
            return Err(SpotWireError::InvalidEnvelope("invalid repo_id or pub_id"));
        }
        Ok(())
    }

    pub fn encode_prefix(&self) -> Result<Vec<u8>, SpotWireError> {
        self.validate()?;
        let repo_bytes = self.repo_id.as_bytes();
        let pub_bytes = self.pub_id.as_bytes();
        let repo_len = u16::try_from(repo_bytes.len())
            .map_err(|_| SpotWireError::InvalidEnvelope("repo_id too long"))?;
        let pub_len = u16::try_from(pub_bytes.len())
            .map_err(|_| SpotWireError::InvalidEnvelope("pub_id too long"))?;
        let mut out = Vec::with_capacity(16 + repo_bytes.len() + pub_bytes.len());
        out.extend_from_slice(&VBSP_MAGIC);
        out.push(self.version);
        out.push(self.suite);
        out.push(self.kind as u8);
        out.push(self.flags);
        out.extend_from_slice(&self.part_index.to_be_bytes());
        out.extend_from_slice(&self.part_count.to_be_bytes());
        out.extend_from_slice(&repo_len.to_be_bytes());
        out.extend_from_slice(&pub_len.to_be_bytes());
        out.extend_from_slice(repo_bytes);
        out.extend_from_slice(pub_bytes);
        Ok(out)
    }
}

/// Parse the header prefix from `vbSp` chunk bytes and return `(header, header_end_offset)`.
pub fn parse_vbsp_header(chunk: &[u8]) -> Result<(VbspHeader, usize), SpotWireError> {
    if chunk.len() < 16 {
        return Err(SpotWireError::InvalidEnvelope("chunk shorter than header"));
    }
    if chunk[0..4] != VBSP_MAGIC {
        return Err(SpotWireError::InvalidEnvelope("bad magic"));
    }
    let version = chunk[4];
    if version != VBSP_VERSION_1 {
        return Err(SpotWireError::UnsupportedVersion(version));
    }
    let suite = chunk[5];
    if !matches!(suite, VBSP_SUITE_PLAIN | VBSP_SUITE_CHACHA20_POLY1305) {
        return Err(SpotWireError::UnsupportedSuite(suite));
    }
    let kind = SpotDocumentKind::from_u8(chunk[6])?;
    let flags = chunk[7];
    if flags != 0 {
        return Err(SpotWireError::UnsupportedFlags(flags));
    }
    let part_index = u16::from_be_bytes([chunk[8], chunk[9]]);
    let part_count = u16::from_be_bytes([chunk[10], chunk[11]]);
    let repo_len = usize::from(u16::from_be_bytes([chunk[12], chunk[13]]));
    let pub_len = usize::from(u16::from_be_bytes([chunk[14], chunk[15]]));
    let header_end = 16usize
        .checked_add(repo_len)
        .and_then(|v| v.checked_add(pub_len))
        .ok_or(SpotWireError::InvalidEnvelope("header length overflow"))?;
    let overhead = if suite == VBSP_SUITE_PLAIN {
        32
    } else {
        NONCE_LEN + TAG_LEN
    };
    if chunk.len() < header_end + overhead {
        return Err(SpotWireError::InvalidEnvelope("truncated envelope"));
    }
    let repo_id = std::str::from_utf8(&chunk[16..16 + repo_len])
        .map_err(|_| SpotWireError::InvalidEnvelope("non-utf8 repo_id"))?
        .to_owned();
    let pub_id = std::str::from_utf8(&chunk[16 + repo_len..header_end])
        .map_err(|_| SpotWireError::InvalidEnvelope("non-utf8 pub_id"))?
        .to_owned();
    let header = VbspHeader {
        version,
        suite,
        kind,
        flags,
        part_index,
        part_count,
        repo_id,
        pub_id,
    };
    header.validate()?;
    Ok((header, header_end))
}

/// Seal one plaintext slice into a `vbSp` chunk payload using ChaCha20-Poly1305.
pub(crate) fn seal_vbsp_chunk(
    header: &VbspHeader,
    key: &SpotProtection,
    nonce_bytes: [u8; NONCE_LEN],
    plaintext: &[u8],
) -> Result<Vec<u8>, SpotWireError> {
    let mut prefix = header.encode_prefix()?;
    if key.suite()? != header.suite {
        return Err(SpotWireError::UnsupportedSuite(header.suite));
    }
    let SpotProtection::Encrypted(key) = key else {
        let tag = Sha256::new()
            .chain_update(&prefix)
            .chain_update(plaintext)
            .finalize();
        prefix.extend_from_slice(&tag);
        prefix.extend_from_slice(plaintext);
        return Ok(prefix);
    };
    let unbound = UnboundKey::new(&CHACHA20_POLY1305, key.as_bytes())
        .map_err(|_| SpotWireError::InvalidKey)?;
    let aead = LessSafeKey::new(unbound);
    let mut in_out = plaintext.to_vec();
    aead.seal_in_place_append_tag(
        Nonce::assume_unique_for_key(nonce_bytes),
        Aad::from(prefix.as_slice()),
        &mut in_out,
    )
    .map_err(|_| SpotWireError::AuthenticationFailed)?;
    let mut out = Vec::with_capacity(prefix.len() + NONCE_LEN + in_out.len());
    out.extend_from_slice(&prefix);
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&in_out);
    Ok(out)
}

/// Authenticate and decrypt one `vbSp` chunk payload.
pub(crate) fn open_vbsp_chunk(
    chunk: &[u8],
    key: &SpotProtection,
) -> Result<(VbspHeader, Vec<u8>), SpotWireError> {
    let (header, header_end) = parse_vbsp_header(chunk)?;
    if key.suite()? != header.suite {
        return Err(SpotWireError::UnsupportedSuite(header.suite));
    }
    let SpotProtection::Encrypted(key) = key else {
        let (tag, plaintext) = chunk[header_end..].split_at(32);
        let computed = Sha256::new()
            .chain_update(&chunk[..header_end])
            .chain_update(plaintext)
            .finalize();
        if tag != &computed[..] {
            return Err(SpotWireError::AuthenticationFailed);
        }
        return Ok((header, plaintext.to_vec()));
    };
    let nonce_arr: [u8; NONCE_LEN] = chunk[header_end..header_end + NONCE_LEN]
        .try_into()
        .map_err(|_| SpotWireError::InvalidEnvelope("bad nonce slice"))?;
    let unbound = UnboundKey::new(&CHACHA20_POLY1305, key.as_bytes())
        .map_err(|_| SpotWireError::InvalidKey)?;
    let aead = LessSafeKey::new(unbound);
    let mut buf = chunk[header_end + NONCE_LEN..].to_vec();
    let plain_len = aead
        .open_in_place(
            Nonce::assume_unique_for_key(nonce_arr),
            Aad::from(&chunk[..header_end]),
            &mut buf,
        )
        .map_err(|_| SpotWireError::AuthenticationFailed)?
        .len();
    buf.truncate(plain_len);
    Ok((header, buf))
}

/// Compute `doc_sha256` over canonical part-ordered `vbSp` chunk payloads.
pub fn doc_sha256(ordered_vbsp_chunks: &[&[u8]]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"vibe-spot-doc-v1\0");
    for chunk in ordered_vbsp_chunks {
        let len = chunk.len() as u64;
        hasher.update(len.to_be_bytes());
        hasher.update(chunk);
    }
    format!("{:x}", hasher.finalize())
}

fn chunk_crc(chunk_type: &[u8; 4], data: &[u8]) -> u32 {
    let mut hasher = crc32fast::Hasher::new();
    hasher.update(chunk_type);
    hasher.update(data);
    hasher.finalize()
}

/// Inject exactly one `vbSp` chunk right before `IEND` of a valid PNG.
pub fn inject_vbsp_chunk(png_bytes: &[u8], vbsp_data: &[u8]) -> Result<Vec<u8>, SpotWireError> {
    let total_est = png_bytes
        .len()
        .checked_add(vbsp_data.len())
        .and_then(|v| v.checked_add(12))
        .ok_or(SpotWireError::LimitExceeded("PNG length overflow"))?;
    if total_est > MAX_PART_PNG_BYTES {
        return Err(SpotWireError::LimitExceeded("part PNG exceeds 16 MiB"));
    }
    if png_bytes.len() < 8 || png_bytes[..8] != PNG_SIGNATURE {
        return Err(SpotWireError::InvalidPng("missing PNG signature"));
    }
    let mut pos = 8usize;
    let mut iend_pos = None;
    while pos < png_bytes.len() {
        if png_bytes.len() - pos < 12 {
            return Err(SpotWireError::InvalidPng("truncated chunk header"));
        }
        let len = usize::try_from(u32::from_be_bytes([
            png_bytes[pos],
            png_bytes[pos + 1],
            png_bytes[pos + 2],
            png_bytes[pos + 3],
        ]))
        .map_err(|_| SpotWireError::InvalidPng("chunk length overflow"))?;
        let chunk_type: [u8; 4] = [
            png_bytes[pos + 4],
            png_bytes[pos + 5],
            png_bytes[pos + 6],
            png_bytes[pos + 7],
        ];
        let next = pos
            .checked_add(12)
            .and_then(|v| v.checked_add(len))
            .ok_or(SpotWireError::InvalidPng("chunk offset overflow"))?;
        if next > png_bytes.len() {
            return Err(SpotWireError::InvalidPng("chunk extends past EOF"));
        }
        let data = &png_bytes[pos + 8..pos + 8 + len];
        let stored_crc = u32::from_be_bytes([
            png_bytes[pos + 8 + len],
            png_bytes[pos + 9 + len],
            png_bytes[pos + 10 + len],
            png_bytes[pos + 11 + len],
        ]);
        if chunk_crc(&chunk_type, data) != stored_crc {
            return Err(SpotWireError::InvalidChunkCrc);
        }
        if chunk_type == VBSP_CHUNK_TYPE {
            return Err(SpotWireError::DuplicatePayloadChunk);
        }
        if chunk_type == *b"IEND" {
            if len != 0 || next != png_bytes.len() {
                return Err(SpotWireError::InvalidPng(
                    "malformed or trailing bytes after IEND",
                ));
            }
            iend_pos = Some(pos);
            break;
        }
        pos = next;
    }
    let iend_at = iend_pos.ok_or(SpotWireError::InvalidPng("missing IEND chunk"))?;
    let vbsp_len = u32::try_from(vbsp_data.len())
        .map_err(|_| SpotWireError::LimitExceeded("vbSp chunk exceeds u32"))?;
    let crc = chunk_crc(&VBSP_CHUNK_TYPE, vbsp_data);
    let mut out = Vec::with_capacity(total_est);
    out.extend_from_slice(&png_bytes[..iend_at]);
    out.extend_from_slice(&vbsp_len.to_be_bytes());
    out.extend_from_slice(&VBSP_CHUNK_TYPE);
    out.extend_from_slice(vbsp_data);
    out.extend_from_slice(&crc.to_be_bytes());
    out.extend_from_slice(&png_bytes[iend_at..]);
    Ok(out)
}

/// Verify PNG framing and CRC-32s, extracting the single `vbSp` chunk payload.
pub fn extract_vbsp_chunk(png_bytes: &[u8]) -> Result<Vec<u8>, SpotWireError> {
    if png_bytes.len() > MAX_PART_PNG_BYTES {
        return Err(SpotWireError::LimitExceeded("part PNG exceeds 16 MiB"));
    }
    if png_bytes.len() < 8 || png_bytes[..8] != PNG_SIGNATURE {
        return Err(SpotWireError::InvalidPng("missing PNG signature"));
    }
    let mut pos = 8usize;
    let mut found: Option<Vec<u8>> = None;
    let mut saw_ihdr = false;
    let mut saw_iend = false;
    while pos < png_bytes.len() {
        if png_bytes.len() - pos < 12 {
            return Err(SpotWireError::InvalidPng("truncated chunk header"));
        }
        let len = usize::try_from(u32::from_be_bytes([
            png_bytes[pos],
            png_bytes[pos + 1],
            png_bytes[pos + 2],
            png_bytes[pos + 3],
        ]))
        .map_err(|_| SpotWireError::InvalidPng("chunk length overflow"))?;
        let chunk_type: [u8; 4] = [
            png_bytes[pos + 4],
            png_bytes[pos + 5],
            png_bytes[pos + 6],
            png_bytes[pos + 7],
        ];
        let next = pos
            .checked_add(12)
            .and_then(|v| v.checked_add(len))
            .ok_or(SpotWireError::InvalidPng("chunk offset overflow"))?;
        if next > png_bytes.len() {
            return Err(SpotWireError::InvalidPng("chunk extends past EOF"));
        }
        let data = &png_bytes[pos + 8..pos + 8 + len];
        let stored_crc = u32::from_be_bytes([
            png_bytes[pos + 8 + len],
            png_bytes[pos + 9 + len],
            png_bytes[pos + 10 + len],
            png_bytes[pos + 11 + len],
        ]);
        if chunk_crc(&chunk_type, data) != stored_crc {
            return Err(SpotWireError::InvalidChunkCrc);
        }
        if chunk_type == *b"IHDR" {
            if len != 13 {
                return Err(SpotWireError::InvalidPng("invalid IHDR length"));
            }
            let width = u32::from_be_bytes([data[0], data[1], data[2], data[3]]);
            let height = u32::from_be_bytes([data[4], data[5], data[6], data[7]]);
            if width == 0
                || height == 0
                || width > super::MAX_COVER_WIDTH
                || height > super::MAX_COVER_HEIGHT
            {
                return Err(SpotWireError::CoverLimitExceeded);
            }
            saw_ihdr = true;
        } else if chunk_type == VBSP_CHUNK_TYPE {
            if found.is_some() {
                return Err(SpotWireError::DuplicatePayloadChunk);
            }
            found = Some(data.to_vec());
        } else if chunk_type == *b"IEND" {
            if len != 0 || next != png_bytes.len() {
                return Err(SpotWireError::InvalidPng("trailing bytes after IEND"));
            }
            saw_iend = true;
            break;
        }
        pos = next;
    }
    if !saw_ihdr || !saw_iend {
        return Err(SpotWireError::InvalidPng("missing IHDR or IEND"));
    }
    found.ok_or(SpotWireError::MissingPayloadChunk)
}

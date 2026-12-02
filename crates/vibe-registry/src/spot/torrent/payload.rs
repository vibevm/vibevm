//! Single-file torrent payload framing; encrypted swarms expose only opaque IDs.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-087#WIRE-PROTECTION");

use std::path::{Path, PathBuf};

use vibe_safefs::{Project, ensure_safe_component};

use super::config::digest;
use crate::spot::wire::{
    MAX_ENCRYPTED_TOTAL_BYTES, SpotDocumentKind, SpotProtection, SpotWireError,
    VBSP_SUITE_CHACHA20_POLY1305, VBSP_VERSION_1, VbspHeader,
    envelope::{open_vbsp_chunk, seal_vbsp_chunk},
};

pub struct PreparedTorrentPayload {
    pub path: PathBuf,
    pub filename: String,
    pub bytes: Vec<u8>,
    pub payload_doc_sha256: String,
}

/// Produce and stage exactly the bytes served to BitTorrent peers.
#[allow(clippy::too_many_arguments)]
pub fn prepare_torrent_payload(
    archive_bytes: &[u8],
    key: &SpotProtection,
    repo_id: &str,
    pub_id: &str,
    stage_root: &Path,
    zip: bool,
    _group: &str,
    name: &str,
    version: &str,
) -> Result<PreparedTorrentPayload, SpotWireError> {
    if archive_bytes.len() > MAX_ENCRYPTED_TOTAL_BYTES {
        return Err(SpotWireError::LimitExceeded(
            "torrent payload exceeds 256 MiB",
        ));
    }
    let (filename, bytes) = match key {
        SpotProtection::Encrypted(_) => {
            let header = VbspHeader {
                version: VBSP_VERSION_1,
                suite: VBSP_SUITE_CHACHA20_POLY1305,
                kind: SpotDocumentKind::Package,
                flags: 0,
                part_index: 0,
                part_count: 1,
                repo_id: repo_id.to_owned(),
                pub_id: pub_id.to_owned(),
            };
            // Validate before allocating/encrypting or deriving a filename.
            header.validate()?;
            let mut nonce = [0; 12];
            getrandom::fill(&mut nonce)
                .map_err(|_| SpotWireError::InvalidEnvelope("nonce generation failed"))?;
            (
                format!("{pub_id}.vbsp"),
                seal_vbsp_chunk(&header, key, nonce, archive_bytes)?,
            )
        }
        SpotProtection::Plain | SpotProtection::Raw => {
            if name.is_empty() || version.is_empty() {
                return Err(SpotWireError::InvalidPayload(
                    "missing package name or version",
                ));
            }
            let extension = if zip && key.is_raw() { "zip" } else { "tar.gz" };
            (
                format!("{name}-{version}.{extension}"),
                archive_bytes.to_vec(),
            )
        }
    };
    if bytes.len() > MAX_ENCRYPTED_TOTAL_BYTES {
        return Err(SpotWireError::LimitExceeded(
            "torrent payload exceeds 256 MiB",
        ));
    }
    ensure_safe_component(&filename)
        .map_err(|_| SpotWireError::InvalidPayload("unsafe torrent payload filename"))?;
    let project = Project::open(stage_root).map_err(safe_io)?;
    let directory = project.root_dir().map_err(safe_io)?;
    project
        .write_atomic_durable_in(&directory, &filename, &bytes)
        .map_err(|error| SpotWireError::Io(std::io::Error::other(error.to_string())))?;
    Ok(PreparedTorrentPayload {
        path: directory.join(&filename),
        filename,
        payload_doc_sha256: digest(&bytes),
        bytes,
    })
}

/// Protection is selected by enrollment, not by inspecting untrusted bytes.
/// An encrypted enrollment never falls back to an archive or a plain envelope.
pub fn open_torrent_payload(
    bytes: &[u8],
    key: &SpotProtection,
    expected_repo_id: &str,
    expected_pub_id: Option<&str>,
) -> Result<Vec<u8>, SpotWireError> {
    if bytes.len() > MAX_ENCRYPTED_TOTAL_BYTES {
        return Err(SpotWireError::LimitExceeded(
            "torrent payload exceeds 256 MiB",
        ));
    }
    match key {
        SpotProtection::Encrypted(_) => {
            let (header, plaintext) = open_vbsp_chunk(bytes, key)?;
            if header.kind != SpotDocumentKind::Package
                || header.repo_id != expected_repo_id
                || expected_pub_id.is_some_and(|id| id != header.pub_id)
                || header.part_index != 0
                || header.part_count != 1
            {
                return Err(SpotWireError::InvalidEnvelope(
                    "torrent package binding mismatch",
                ));
            }
            Ok(plaintext)
        }
        SpotProtection::Plain | SpotProtection::Raw => Ok(bytes.to_vec()),
    }
}

fn safe_io(error: anyhow::Error) -> SpotWireError {
    SpotWireError::Io(std::io::Error::other(error.to_string()))
}

#[cfg(test)]
#[path = "payload_tests.rs"]
mod tests;

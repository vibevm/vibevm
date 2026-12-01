//! Prepare a durable payload seed and publish only its compact carrier through Telegram.
use std::time::{SystemTime, UNIX_EPOCH};

use super::receipt::PublishReceipt;
use super::{PublishPackageRequest, SpotPublishError};
use crate::spot::torrent::{
    config::{TorrentCatalogEntry, TorrentRole, TorrentStore},
    metainfo, payload,
};
use crate::spot::wire::{
    CoverSpec, EncodeOptions, SpotDocumentKind, SpotProtection, SpotRedirectPayload,
    encode_document_parts,
};
use base64::Engine as _;

fn failure(e: impl std::fmt::Display) -> SpotPublishError {
    SpotPublishError::Io(e.to_string())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn prepare(
    req: &PublishPackageRequest,
    receipt: &PublishReceipt,
    key: &SpotProtection,
    archive: &[u8],
    root: &std::path::Path,
    cover: CoverSpec,
) -> Result<(Vec<Vec<u8>>, String), SpotPublishError> {
    let target = req
        .torrent
        .as_ref()
        .ok_or_else(|| failure("missing torrent publication target"))?;
    if !receipt.uploaded_parts.is_empty() {
        return Err(failure(
            "incomplete torrent carrier upload requires reconciliation before retry",
        ));
    }
    let store = TorrentStore::open(&target.settings_dir).map_err(failure)?;
    let settings = store.load_settings().map_err(failure)?;
    let mut trackers = target.trackers.clone();
    for tracker in &settings.default_trackers {
        if !trackers.contains(tracker) {
            trackers.push(tracker.clone());
        }
    }
    let prepared = payload::prepare_torrent_payload(
        archive,
        key,
        &req.repo_id,
        &receipt.pub_id,
        root,
        req.zip,
        &receipt.group,
        &receipt.name,
        &receipt.version,
    )?;
    let created =
        metainfo::create_single_file_torrent(&prepared.path, &trackers, Some(&prepared.filename))
            .map_err(failure)?;
    let payload_path = store
        .save_verified_payload(
            &created.info_hash_hex,
            &prepared.filename,
            &prepared.bytes,
            &prepared.payload_doc_sha256,
        )
        .map_err(failure)?;
    let torrent_path = store
        .save_metainfo(&created.info_hash_hex, &created.torrent_bytes)
        .map_err(failure)?;
    store
        .upsert_entry(TorrentCatalogEntry {
            info_hash: created.info_hash_hex.clone(),
            name: created.filename.clone(),
            repo_name: target.repo_name.clone(),
            repo_id: Some(req.repo_id.clone()),
            package_coord: Some(format!(
                "{}/{}@{}",
                receipt.group, receipt.name, receipt.version
            )),
            encrypted: matches!(key, SpotProtection::Encrypted(_)),
            payload_sha256: prepared.payload_doc_sha256.clone(),
            content_sha256: Some(receipt.content_sha256.clone()),
            total_bytes: created.total_bytes,
            trackers,
            magnet_uri: created.magnet_uri.clone(),
            torrent_file_path: torrent_path,
            payload_dir: payload_path
                .parent()
                .ok_or_else(|| failure("missing payload directory"))?
                .to_path_buf(),
            payload_filename: prepared.filename,
            paused: false,
            role: TorrentRole::Seed,
            created_at_unix: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(failure)?
                .as_secs(),
        })
        .map_err(failure)?;
    if key.is_raw() {
        let digest = crate::spot::wire::raw::digest(&created.torrent_bytes);
        return Ok((vec![created.torrent_bytes], digest));
    }
    let redirect = SpotRedirectPayload {
        schema: 1,
        protocol: "vibe-spot-redirect/1".into(),
        required_features: vec![],
        target_type: vibe_core::spot::SpotTransportKind::Torrent,
        target_locator: created.magnet_uri,
        expected_doc_sha256: prepared.payload_doc_sha256,
        expected_content_sha256: receipt.content_sha256.clone(),
        target_pub_id: Some(receipt.pub_id.clone()),
        torrent_b64: Some(base64::engine::general_purpose::STANDARD.encode(created.torrent_bytes)),
    };
    Ok(encode_document_parts(
        &EncodeOptions {
            repo_id: req.repo_id.clone(),
            pub_id: receipt.pub_id.clone(),
            kind: SpotDocumentKind::Redirect,
            max_chunk_plaintext: req.max_chunk_plaintext.max(1024),
            cover,
        },
        key,
        &redirect.to_json_bytes()?,
    )?)
}

/// The carrier readback authenticates metainfo, never treats it as an archive.
pub(super) fn verify_raw_carrier(bytes: &[u8], digest: &str) -> Result<(), SpotPublishError> {
    if bytes.len() > 2 * 1024 * 1024 || crate::spot::wire::raw::digest(bytes) != digest {
        return Err(failure("torrent carrier digest or size mismatch"));
    }
    metainfo::inspect_torrent_bytes(bytes).map_err(failure)?;
    Ok(())
}

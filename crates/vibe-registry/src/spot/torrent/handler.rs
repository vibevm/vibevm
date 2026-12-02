//! Authenticated BitTorrent redirect target with offline-first verified payload lookup.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-087#WIRE-REDIRECT");
use std::{path::PathBuf, time::Duration};

use super::{
    config::{TorrentCatalogEntry, TorrentRole, TorrentStore},
    engine::{TorrentEngine, TorrentSessionOverrides},
    metainfo, payload,
};
use crate::spot::{
    resolve::{SpotResolveError, SpotTargetHandler, TargetFetchOutcome, TargetFetchRequest},
    wire::{MAX_ENCRYPTED_TOTAL_BYTES, SpotProtection, SpotWireError, raw::digest},
};
use vibe_core::spot::SpotTransportKind;

pub struct LibrqbitTorrentHandler {
    pub settings_dir: PathBuf,
    pub repo_id: String,
    pub key: SpotProtection,
    pub extra_trackers: Vec<String>,
    pub session_override: Option<TorrentSessionOverrides>,
}

fn failure(_: impl std::fmt::Display) -> SpotResolveError {
    SpotWireError::InvalidPayload("torrent payload operation failed").into()
}

// BEP-9 permits either hexadecimal or base32 btih values for the same swarm.
fn canonical_hash(value: &str) -> String {
    if value.len() != 32 {
        return value.to_ascii_lowercase();
    }
    let mut buffer = 0u32;
    let mut bits = 0u32;
    let mut decoded = Vec::with_capacity(20);
    for c in value.bytes().map(|b| b.to_ascii_uppercase()) {
        let digit = match c {
            b'A'..=b'Z' => c - b'A',
            b'2'..=b'7' => c - b'2' + 26,
            _ => return value.to_ascii_lowercase(),
        };
        buffer = (buffer << 5) | u32::from(digit);
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            decoded.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    decoded.iter().map(|b| format!("{b:02x}")).collect()
}

impl SpotTargetHandler for LibrqbitTorrentHandler {
    fn canonical_target_id(&self, locator: &str, _target_pub_id: Option<&str>) -> String {
        if let Ok(url) = reqwest::Url::parse(locator.trim())
            && url.scheme() == "magnet"
        {
            for (key, value) in url.query_pairs() {
                if key == "xt" && value.to_ascii_lowercase().starts_with("urn:btih:") {
                    return format!("torrent:{}", canonical_hash(&value[9..]));
                }
            }
        }
        format!("torrent:{}", locator.trim())
    }
    fn fetch(&self, req: &TargetFetchRequest<'_>) -> Result<TargetFetchOutcome, SpotResolveError> {
        if req.target_type != SpotTransportKind::Torrent {
            return Err(SpotResolveError::UnsupportedTargetType {
                target_type: req.target_type,
                hop: req.hop,
            });
        }
        let store = TorrentStore::open(&self.settings_dir).map_err(failure)?;
        let meta = req
            .torrent_bytes
            .map(metainfo::inspect_torrent_bytes)
            .transpose()
            .map_err(failure)?;
        if meta
            .as_ref()
            .is_some_and(|m| m.total_bytes > MAX_ENCRYPTED_TOTAL_BYTES as u64)
        {
            return Err(failure("torrent payload exceeds size bound"));
        }
        let info_hash = meta.as_ref().map(|m| m.info_hash_hex.clone()).or_else(|| {
            let url = reqwest::Url::parse(req.locator).ok()?;
            url.query_pairs().find_map(|(k, v)| {
                (k == "xt")
                    .then(|| v.strip_prefix("urn:btih:").map(str::to_ascii_lowercase))
                    .flatten()
            })
        });
        let cached = info_hash
            .as_deref()
            .map(|hash| store.cached_payload(hash, req.expected_doc_sha256))
            .transpose()
            .map_err(failure)?
            .flatten();
        let (bytes, bytes_fetched) = if let Some(bytes) = cached {
            (bytes, 0)
        } else {
            if req.offline {
                return Err(SpotResolveError::OfflineNetworkForbidden { hop: req.hop });
            }
            let settings = store.load_settings().map_err(failure)?;
            let stage = tempfile::tempdir_in(store.root()).map_err(failure)?;
            let downloaded = TorrentEngine::download_once(
                &settings,
                req.torrent_bytes,
                req.locator,
                &self.extra_trackers,
                stage.path(),
                Duration::from_secs(settings.download_timeout_secs),
                self.session_override.as_ref(),
            )
            .map_err(failure)?;
            if downloaded.bytes.len() > MAX_ENCRYPTED_TOTAL_BYTES
                || digest(&downloaded.bytes) != req.expected_doc_sha256
            {
                return Err(SpotResolveError::DocDigestMismatch { hop: req.hop });
            }
            // Authentication precedes persistence: corrupt or wrong-key payloads are never catalogued.
            payload::open_torrent_payload(
                &downloaded.bytes,
                &self.key,
                &self.repo_id,
                req.target_pub_id,
            )?;
            if settings.keep_seeding_after_download
                && let (Some(meta), Some(torrent)) = (&meta, req.torrent_bytes)
            {
                let path = store
                    .save_verified_payload(
                        &meta.info_hash_hex,
                        &downloaded.filename,
                        &downloaded.bytes,
                        req.expected_doc_sha256,
                    )
                    .map_err(failure)?;
                let torrent_path = store
                    .save_metainfo(&meta.info_hash_hex, torrent)
                    .map_err(failure)?;
                store
                    .upsert_entry(TorrentCatalogEntry {
                        info_hash: meta.info_hash_hex.clone(),
                        name: meta.name.clone(),
                        repo_name: None,
                        repo_id: Some(self.repo_id.clone()),
                        package_coord: None,
                        encrypted: matches!(&self.key, SpotProtection::Encrypted(_)),
                        payload_sha256: req.expected_doc_sha256.into(),
                        content_sha256: Some(req.expected_content_sha256.into()),
                        total_bytes: downloaded.bytes.len() as u64,
                        trackers: meta.trackers.clone(),
                        magnet_uri: meta.magnet_uri.clone(),
                        torrent_file_path: torrent_path,
                        payload_dir: path
                            .parent()
                            .ok_or_else(|| failure("missing seed directory"))?
                            .to_path_buf(),
                        payload_filename: downloaded.filename.clone(),
                        paused: false,
                        role: TorrentRole::Downloaded,
                        created_at_unix: std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map_err(failure)?
                            .as_secs(),
                    })
                    .map_err(failure)?;
            }
            let size = downloaded.bytes.len();
            (downloaded.bytes, size)
        };
        if bytes.len() > MAX_ENCRYPTED_TOTAL_BYTES || digest(&bytes) != req.expected_doc_sha256 {
            return Err(SpotResolveError::DocDigestMismatch { hop: req.hop });
        }
        let archive_bytes =
            payload::open_torrent_payload(&bytes, &self.key, &self.repo_id, req.target_pub_id)?;
        Ok(TargetFetchOutcome::TerminalPackage {
            archive_bytes,
            actual_doc_sha256: req.expected_doc_sha256.into(),
            bytes_fetched,
        })
    }
}

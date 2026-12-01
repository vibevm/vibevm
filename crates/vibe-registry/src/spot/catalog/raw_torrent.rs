//! Raw torrent attachments are authenticated by META before inspecting or transferring.
use super::*;
use crate::spot::torrent::{config::TorrentStore, engine::TorrentEngine, metainfo};
impl SpotCatalogClient {
    pub(super) fn torrent_trackers(&self) -> Vec<String> {
        self.data_endpoint
            .as_ref()
            .and_then(|e| e.url.as_ref())
            .filter(|url| {
                url.starts_with("udp://")
                    || url.starts_with("http://")
                    || url.starts_with("https://")
            })
            .cloned()
            .into_iter()
            .collect()
    }
    pub(super) fn raw_torrent_archive(
        &self,
        e: &SpotMetaEntry,
    ) -> Result<Vec<u8>, SpotCatalogError> {
        let failure = |_: anyhow::Error| SpotCatalogError::Io("torrent operation failed".into());
        let cache = format!("torrent_{}.bin", e.doc_sha256);
        let metainfo = if let Some(b) =
            self.storage
                .read_peer_cache_file(&self.account.account_id, &self.peer.id, &cache)?
        {
            b
        } else {
            if self.offline {
                return Err(SpotCatalogError::OfflineCacheMiss);
            }
            let mut before = None;
            let mid = e
                .part_locators
                .first()
                .and_then(|s| s.strip_prefix("msg:"))
                .and_then(|s| s.parse::<u64>().ok());
            let mut result = None;
            for _ in 0..1024 {
                let (messages, more) = if !self.peer.kind.uses_per_account_message_ids() {
                    let id = mid.ok_or_else(|| {
                        SpotCatalogError::Io("missing torrent message locator".into())
                    })?;
                    (
                        self.transport
                            .get_message_by_id(&self.account.session, &self.peer.id, id)?
                            .into_iter()
                            .collect::<Vec<_>>(),
                        false,
                    )
                } else {
                    let page = self.transport.get_history_page(
                        &self.account.session,
                        &self.peer.id,
                        before,
                        100,
                    )?;
                    (page.messages, page.has_more)
                };
                let next = messages.iter().map(|m| m.local_msg_id).min();
                for m in messages {
                    if let Some(d) = m.document {
                        if d.mime_type != "application/x-bittorrent" {
                            continue;
                        }
                        let b = self.transport.download_document_limited(
                            &self.account.session,
                            &self.peer.id,
                            &d.doc_id,
                            2 * 1024 * 1024,
                        )?;
                        if crate::spot::wire::raw::digest(&b) == e.doc_sha256 {
                            result = Some(b);
                            break;
                        }
                    }
                }
                if result.is_some() || !more || next.is_none() || next == before {
                    break;
                }
                before = next;
            }
            result.ok_or_else(|| {
                SpotCatalogError::Io("authenticated torrent attachment not found".into())
            })?
        };
        if metainfo.len() > 2 * 1024 * 1024
            || crate::spot::wire::raw::digest(&metainfo) != e.doc_sha256
        {
            return Err(SpotCatalogError::Io(
                "torrent attachment digest mismatch".into(),
            ));
        }
        let meta = metainfo::inspect_torrent_bytes(&metainfo)
            .map_err(|_| SpotCatalogError::Io("invalid torrent metainfo".into()))?;
        if meta.total_bytes > crate::spot::wire::MAX_ENCRYPTED_TOTAL_BYTES as u64 {
            return Err(SpotCatalogError::Io(
                "torrent payload exceeds size bound".into(),
            ));
        }
        self.storage.write_peer_cache_file(
            &self.account.account_id,
            &self.peer.id,
            &cache,
            &metainfo,
        )?;
        let store = TorrentStore::open(&self.settings_dir).map_err(failure)?;
        if let Some(entry) = store.get_entry(&meta.info_hash_hex).map_err(failure)?
            && let Some(bytes) = store
                .cached_payload(&meta.info_hash_hex, &entry.payload_sha256)
                .map_err(failure)?
        {
            return Ok(bytes);
        }
        if self.offline {
            return Err(SpotCatalogError::OfflineCacheMiss);
        }
        let settings = store.load_settings().map_err(failure)?;
        let stage = tempfile::tempdir_in(store.root())
            .map_err(|_| SpotCatalogError::Io("torrent staging failed".into()))?;
        let downloaded = TorrentEngine::download_once(
            &settings,
            Some(&metainfo),
            &meta.magnet_uri,
            &self.torrent_trackers(),
            stage.path(),
            std::time::Duration::from_secs(settings.download_timeout_secs),
            self.torrent_session_override.as_ref(),
        )
        .map_err(|_| SpotCatalogError::Io("torrent download failed".into()))?;
        Ok(downloaded.bytes)
    }
}

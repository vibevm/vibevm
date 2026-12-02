//! Cache-only and explicitly requested cover previews.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-087#WIRE-PNG");
use super::{SpotCatalogClient, SpotCatalogError};
use crate::spot::accounts::SpotStorageLayout;
use crate::spot::transport::PeerId;
use crate::spot::wire::{self, PreviewRgba, SpotDocumentKind, SpotEntryKind, SpotMetaEntry};

// Presentation can change without changing the package content digest. Include the
// complete authenticated row, notably its publication and message locators.
fn cache_name(entry: &SpotMetaEntry) -> Result<String, SpotCatalogError> {
    let identity = serde_json::to_vec(entry).map_err(|e| SpotCatalogError::Io(e.to_string()))?;
    Ok(format!("preview_{}.img", wire::raw::digest(&identity)))
}

/// Read an existing preview without constructing a transport or opening an account.
pub fn cached_package_cover_preview(
    storage: &SpotStorageLayout,
    account_id: &str,
    peer: &PeerId,
    entry: &SpotMetaEntry,
    max_w: u32,
    max_h: u32,
) -> Result<Option<PreviewRgba>, SpotCatalogError> {
    let path = storage
        .peer_cache_dir(account_id, peer)?
        .join(cache_name(entry)?);
    match std::fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(SpotCatalogError::Io(e.to_string())),
        Ok(m) if !m.file_type().is_file() => Err(SpotCatalogError::Io(
            "preview cache is not a regular file".into(),
        )),
        Ok(_) => Ok(Some(wire::decode_preview_file(&path, max_w, max_h)?)),
    }
}

impl SpotCatalogClient {
    pub fn load_package_cover_preview(
        &self,
        entry: &SpotMetaEntry,
        allow_network: bool,
        max_w: u32,
        max_h: u32,
    ) -> Result<Option<PreviewRgba>, SpotCatalogError> {
        if let Some(preview) = cached_package_cover_preview(
            &self.storage,
            &self.account.account_id,
            &self.peer.id,
            entry,
            max_w,
            max_h,
        )? {
            return Ok(Some(preview));
        }
        if !allow_network
            || self.offline
            || entry.kind != SpotEntryKind::Package
            || self.peer.kind.uses_per_account_message_ids()
        {
            return Ok(None);
        }
        // The first locator is the only one needed for presentation; never fetch other parts.
        for locator in entry.part_locators.iter().take(1) {
            let Some(id) = locator
                .strip_prefix("msg:")
                .and_then(|s| s.parse::<u64>().ok())
            else {
                continue;
            };
            let Some(message) =
                self.transport
                    .get_message_by_id(&self.account.session, &self.peer.id, id)?
            else {
                continue;
            };
            let Some(doc) = message.document else {
                continue;
            };
            let bytes = if self.key.is_raw() {
                // Raw locators are the only available binding without downloading the archive.
                if entry.part_count != 1
                    || !matches!(
                        doc.mime_type.as_str(),
                        "application/gzip" | "application/zip"
                    )
                {
                    continue;
                }
                match self.transport.download_message_thumbnail(
                    &self.account.session,
                    &self.peer.id,
                    id,
                    512 * 1024,
                )? {
                    Some(bytes) if bytes.len() <= 512 * 1024 => bytes,
                    _ => return Ok(None),
                }
            } else {
                const LIMIT: usize = 8 * 1024 * 1024;
                if doc.size_bytes > LIMIT {
                    continue;
                }
                let bytes = self.transport.download_document_limited(
                    &self.account.session,
                    &self.peer.id,
                    &doc.doc_id,
                    LIMIT,
                )?;
                if bytes.len() > LIMIT {
                    continue;
                }
                let Ok(summary) = wire::inspect_png_header(&bytes) else {
                    continue;
                };
                let h = summary.header;
                if h.repo_id != self.repo_id
                    || h.pub_id != entry.pub_id
                    || h.part_count != entry.part_count
                    || h.part_index != 0
                    || h.kind != SpotDocumentKind::Package
                {
                    continue;
                }
                bytes
            };
            let preview = wire::decode_preview_rgba(&bytes, max_w, max_h)?;
            self.storage.write_peer_cache_file(
                &self.account.account_id,
                &self.peer.id,
                &cache_name(entry)?,
                &bytes,
            )?;
            return Ok(Some(preview));
        }
        Ok(None)
    }
}

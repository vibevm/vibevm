//! Verify the original document before caching. Downstream consumers receive their usual verified tar archive.
use super::*;
impl SpotCatalogClient {
    pub(super) fn fetch_raw(
        &self,
        e: SpotMetaEntry,
        lock: Option<&SpotLockRecord>,
    ) -> Result<SpotFetchedPackage, SpotCatalogError> {
        let cache = format!("raw_pkg_{}.bin", e.content_sha256);
        let cached =
            self.storage
                .read_peer_cache_file(&self.account.account_id, &self.peer.id, &cache)?;
        let from_cache = cached.is_some();
        let b = match cached {
            Some(b) => b,
            None if e.kind == crate::spot::wire::SpotEntryKind::Redirect => {
                self.raw_torrent_archive(&e)?
            }
            None if self.offline => return Err(SpotCatalogError::OfflineCacheMiss),
            None => {
                progress::emit(Phase::DownloadPackage(progress::coordinate(
                    &e.group, &e.name, &e.version,
                )));
                crate::spot::peers::raw::archive(
                    &self.account,
                    &self.peer,
                    &e,
                    self.transport.as_ref(),
                )?
                .0
            }
        };
        let stage = crate::spot::wire::extract_and_verify_raw_archive(
            &b,
            &if e.kind == crate::spot::wire::SpotEntryKind::Redirect {
                crate::spot::wire::raw::digest(&b)
            } else {
                e.doc_sha256.clone()
            },
            &e.content_sha256,
            &e.group,
            &e.name,
            &e.version,
        )?;
        if !from_cache {
            self.storage.write_peer_cache_file(
                &self.account.account_id,
                &self.peer.id,
                &cache,
                &b,
            )?;
        }
        let archive_bytes = if b.starts_with(b"PK") {
            crate::spot::wire::pack_package_dir(stage.root())?.0
        } else {
            b
        };
        let fetched = SpotFetchedPackage {
            repo_id: self.repo_id.clone(),
            content_sha256: e.content_sha256.clone(),
            lock_record: SpotLockRecord {
                source_locator: self.source_locator.clone(),
                repo_id: self.repo_id.clone(),
                group: e.group.clone(),
                name: e.name.clone(),
                version: e.version.clone(),
                content_sha256: e.content_sha256.clone(),
            },
            entry: e,
            archive_bytes,
            from_cache,
            hops_followed: 0,
        };
        if let Some(lock) = lock {
            lock.verify_matches(&fetched)?
        }
        Ok(fetched)
    }
}

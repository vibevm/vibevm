//! Per-client cache of verified catalog snapshots.
use super::{SpotCatalogClient, SpotCatalogError};
use crate::spot::peers::{VerifiedHead, resolve_head};
impl SpotCatalogClient {
    /// Resolve the current verified META snapshot (independent of `configured_depth`).
    pub fn resolve_head(
        &self,
        known_min_generation: Option<u64>,
    ) -> Result<VerifiedHead, SpotCatalogError> {
        let mut cached = self.head_cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(head) = cached
            .as_ref()
            .filter(|h| known_min_generation.is_none_or(|min| h.snapshot.generation >= min))
        {
            return Ok(head.clone());
        }
        if !self.offline {
            self.repo_context().read_index();
        }
        let head = resolve_head(
            &self.account,
            &self.peer.id,
            &self.repo_id,
            &self.key,
            Some(&self.storage),
            known_min_generation,
            self.offline,
            self.transport.as_ref(),
        )?;
        *cached = Some(head.clone());
        Ok(head)
    }

    pub fn invalidate_head_cache(&self) {
        *self.head_cache.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
    pub fn resolve_head_fresh(
        &self,
        minimum: Option<u64>,
    ) -> Result<VerifiedHead, SpotCatalogError> {
        self.invalidate_head_cache();
        self.resolve_head(minimum)
    }
}

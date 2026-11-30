//! Explicit same-version refresh and lightweight held-source drift inspection.
use super::*;
use vibe_core::manifest::LockedPackage;
impl MultiRegistryResolver {
    /// Refresh the named held versions without choosing another source or version.
    pub fn with_refresh_locked_for(mut self, keys: &std::collections::BTreeSet<String>) -> Self {
        self.candidate_owner = Arc::new(());
        self.locked_refresh_keys.extend(keys.iter().cloned());
        self
    }
    /// Inspect live metadata without downloading an archive; offline never contacts a source.
    pub fn inspect_locked_drift(
        &self,
        row: &LockedPackage,
    ) -> Result<Option<String>, RegistryError> {
        if self.offline {
            return Ok(None);
        }
        let hash = if crate::spot::is_spot_locator(row.source_url.as_str()) {
            self.held_spot(row)?
                .entry_content_hash(&row.group, row.name.as_str(), &row.version)?
        } else if let Some(dir) = self.locked_directory(row)? {
            let manifest = Manifest::read(dir.join(Manifest::FILENAME))?;
            let package = manifest.require_package()?;
            if package.version != row.version
                || package.group != row.group
                || package.name != row.name.as_str()
            {
                return Ok(None);
            }
            Some(compute_content_hash(&dir)?)
        } else {
            None
        };
        Ok(hash.filter(|hash| hash != row.content_hash.as_str()))
    }
}

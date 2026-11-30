//! Versions available at the retained source.
use super::*;
impl MultiRegistryResolver {
    pub(in crate::multi_registry_resolver) fn locked_versions(
        &self,
        row: &LockedPackage,
    ) -> Result<Vec<semver::Version>, RegistryError> {
        if self
            .locked_refresh_keys
            .contains(&format!("{}/{}", row.group, row.name))
            || !self.updates_locked(&format!("{}/{}", row.group, row.name))
        {
            return Ok(vec![row.version.clone()]);
        }
        self.locked_upstream_versions(row)
    }
    /// List versions at the held source without reselecting a registry.
    pub fn locked_upstream_versions(
        &self,
        row: &LockedPackage,
    ) -> Result<Vec<semver::Version>, RegistryError> {
        explicit::refuse_message_update(row)?;
        if crate::spot::is_spot_locator(row.source_url.as_str()) {
            return self.held_spot(row)?.versions(&row.group, row.name.as_str());
        }
        if let Some(directory) = self.locked_directory(row)? {
            if let Some(registry) = self.locked_directory_registry(row, &directory)? {
                return registry.list_versions(&row.group, row.name.as_str());
            }
            let manifest = Manifest::read(directory.join(Manifest::FILENAME))?;
            return Ok(vec![manifest.require_package()?.version.clone()]);
        }
        if Self::updates_explicit_ref(row) {
            return Ok(vec![self.held_ref_version(row)?]);
        }
        if let Some(repository) = monorepo::monorepo_repository(row) {
            return self.monorepo_versions(row, repository);
        }
        if row.source_kind != Some(SourceKind::Registry) {
            return Err(refusal(
                "legacy source family is ambiguous for version update; replay remains supported",
            ));
        }
        let selection = LockedSelection {
            original: Arc::new(row.clone()),
            row: row.clone(),
            revision: LockedRevision::Replay,
        };
        self.locked_registry(&selection)?
            .list_versions(&row.group, row.name.as_str())
    }
}

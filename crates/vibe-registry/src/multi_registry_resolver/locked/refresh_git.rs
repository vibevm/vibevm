//! Same-version refresh for a cached Git package.
use super::*;
impl MultiRegistryResolver {
    /// Acquire to an empty staging store; verify the source and actual bytes before
    /// reclaiming anything in the machine store. Strict replay never uses this path.
    pub(super) fn refresh_locked_git(
        &self,
        registry: GitPerPackageRegistry,
        resolution: &MultiResolution,
        selection: &LockedSelection,
        root: &Path,
        slot: Option<&Path>,
    ) -> Result<crate::PackageAcquisition, RegistryError> {
        let staging = tempfile::tempdir().map_err(|source| RegistryError::Io {
            path: root.into(),
            source,
        })?;
        let acquired =
            registry.fetch_locked_selection(&resolution.resolved, staging.path(), None, slot)?;
        match acquired {
            crate::PackageAcquisition::InPlace(p) => {
                selection.verify(p.content_hash(), Some(p.resolved_commit()))?;
                Ok(crate::PackageAcquisition::InPlace(
                    p.with_locked_evidence(selection)?,
                ))
            }
            crate::PackageAcquisition::Cached(mut c) => {
                let r = &resolution.resolved;
                let p = c.manifest.require_package()?;
                if p.group != r.group || p.name != r.name || p.version != r.version {
                    return Err(refusal(
                        "refreshed source does not match the held coordinate",
                    ));
                }
                selection.verify(&c.content_hash, c.resolved_commit.as_deref())?;
                crate::git_package_registry::verify_store_entry_against_pin(
                    &c.cache_dir,
                    &c.content_hash,
                    &r.group,
                    &r.name,
                    &r.version,
                )?;
                if let Some(old) = store::lookup_at(root, &r.group, &r.name, &r.version)
                    && compute_content_hash(&old)? != c.content_hash
                {
                    store::remove_entry_at(root, &r.group, &r.name, &r.version)?;
                }
                let inserted = store::insert_at(root, &c.cache_dir, &r.group, &r.name, &r.version)?;
                c.store_reused = Some(matches!(inserted, store::InsertOutcome::AlreadyPresent(_)));
                c.cache_dir = inserted.into_entry();
                crate::git_package_registry::verify_store_entry_against_pin(
                    &c.cache_dir,
                    &c.content_hash,
                    &r.group,
                    &r.name,
                    &r.version,
                )?;
                selection.apply_evidence(&mut c);
                Ok(crate::PackageAcquisition::Cached(c))
            }
        }
    }
}

//! Strict lock admission and lossless ordinary writer dispatch.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-002#LF-CONFIGURED-STATE"
);
use super::*;

impl Lockfile {
    pub fn read(path: impl AsRef<Path>) -> Result<Self> {
        Self::admit(read_toml(path)?)
    }

    /// Parse captured lock bytes with the same admission as a path read.
    /// This lets an owned publication classify exactly the snapshot it may replace.
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-002#LF-CONFIGURED-STATE"
    )]
    pub fn parse_str(text: &str) -> Result<Self> {
        let lockfile = toml::from_str(text).map_err(|source| {
            crate::Error::parse_toml(PathBuf::from(Self::FILENAME), source, text)
        })?;
        Self::admit(lockfile)
    }

    fn admit(lockfile: Self) -> Result<Self> {
        if lockfile.meta.schema_version < CONFIGURATION_SCHEMA_VERSION
            && !lockfile.configurations.is_empty()
        {
            return Err(crate::Error::InvalidLockfile {
                reason: "rich package configuration requires schema8".into(),
            });
        }
        if !matches!(
            lockfile.meta.schema_version,
            LEGACY_SCHEMA_VERSION
                | CONFIGURATION_SCHEMA_VERSION
                | REMAP_SOURCE_SCHEMA_VERSION
                | TEMPLATE_SCHEMA_VERSION
                | DIGESTLESS_TEMPLATE_SCHEMA_VERSION
                | AUTOMATIC_BASIS_SCHEMA_VERSION
                | SUBSKILL_WITNESS_SCHEMA_VERSION
                | FORWARDED_INPUT_SCHEMA_VERSION
                | MULTI_CHOICE_BASIS_SCHEMA_VERSION
                | SUBMITTED_INPUT_SCHEMA_VERSION
                | DORMANT_CHOICE_BASIS_SCHEMA_VERSION
                | FEATURE_DEFAULT_BASIS_SCHEMA_VERSION
                | CLOSURE_FALLBACK_BASIS_SCHEMA_VERSION
                | INTEGER_PROFILE_SUBMITTED_SCHEMA_VERSION
        ) {
            return Err(crate::error::Error::UnsupportedLockfile {
                found: lockfile.meta.schema_version,
                expected: CURRENT_SCHEMA_VERSION,
            });
        }
        lockfile.validate_remap_sources()?;
        lockfile.validate_template_records()?;
        let mut identities = std::collections::BTreeSet::new();
        for package in &lockfile.packages {
            if !identities.insert((&package.group, &package.name)) {
                return Err(crate::Error::InvalidLockfile {
                    reason: format!("duplicate lock package: {}/{}", package.group, package.name),
                });
            }
        }
        lockfile.validate_configurations()?;
        Ok(lockfile)
    }

    pub fn write(&self, path: impl AsRef<Path>) -> Result<()> {
        write_toml(path, &self.for_write()?)
    }
}

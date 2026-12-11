specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-097#REPO-PROVIDER-PACKAGES");

use super::*;

impl Manifest {
    pub const FILENAME: &'static str = "vibe.toml";

    /// Read and validate a `vibe.toml` from disk.
    pub fn read(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let m: Manifest = read_toml(path)?;
        m.validate()?;
        m.validate_system_prompt_beside(path)?;
        Ok(m)
    }

    /// Parse and validate a `vibe.toml` from an in-memory string. Used by
    /// callers that obtain manifest bytes without a filesystem path — e.g.
    /// the registry reading a manifest out of a fetched package tree.
    pub fn parse_str(text: &str) -> Result<Self> {
        let m: Manifest = toml::from_str(text)
            .map_err(|source| Error::parse_toml(PathBuf::from(Self::FILENAME), source, text))?;
        m.validate()?;
        Ok(m)
    }

    /// Write the manifest to disk, preserving operator comments where the
    /// existing file carries any.
    pub fn write(&self, path: impl AsRef<Path>) -> Result<()> {
        write_toml(path, self)
    }

    /// The `[package]` table, or a descriptive error if this manifest is not
    /// a publishable package. Use at call sites that require a package —
    /// the registry, the publisher.
    pub fn require_package(&self) -> Result<&PackageMeta> {
        self.package.as_ref().ok_or_else(|| Error::InvalidManifest {
            reason: "expected a [package] table — this manifest is not a publishable package"
                .to_string(),
        })
    }

    /// The `[project]` table, or a descriptive error if this manifest is not
    /// a plain project.
    pub fn require_project(&self) -> Result<&ProjectSection> {
        self.project.as_ref().ok_or_else(|| Error::InvalidManifest {
            reason: "expected a [project] table — this manifest is not a plain project".to_string(),
        })
    }

    /// A `PackageRef` pinning this package to its exact version. Errors if
    /// the manifest is not a package.
    pub fn as_package_ref(&self) -> Result<PackageRef> {
        self.require_package()?.as_package_ref()
    }

    /// The first configured registry, if any.
    pub fn primary_registry(&self) -> Option<&RegistrySection> {
        self.registries.first()
    }

    /// Registry with the given local name, if any.
    pub fn registry_by_name(&self, name: &str) -> Option<&RegistrySection> {
        self.registries.iter().find(|r| r.name == name)
    }

    /// Mirror entries targeting the given registry name, plus any `"*"`
    /// wildcards, sorted by priority ascending.
    pub fn mirrors_for<'a>(&'a self, registry_name: &str) -> Vec<&'a MirrorSection> {
        let mut v: Vec<&'a MirrorSection> = self
            .mirrors
            .iter()
            .filter(|m| m.of == registry_name || m.of == "*")
            .collect();
        v.sort_by_key(|m| m.priority);
        v
    }
}

use super::*;

impl VersionStore {
    /// `<root>/bin` — the shim directory that goes on PATH (PROP-019 §2.5).
    pub fn shim_dir(&self) -> PathBuf {
        self.root.join("bin")
    }

    /// `<root>/vibevm` — the data root.
    pub fn data_dir(&self) -> PathBuf {
        self.root.join("vibevm")
    }

    /// `<root>/vibevm/versions`.
    pub fn versions_dir(&self) -> PathBuf {
        self.data_dir().join("versions")
    }

    /// `<root>/vibevm/versions/<kind>/<id>` — the parent of a version's
    /// instance dirs.
    pub fn version_id_dir(&self, id: &VersionId) -> PathBuf {
        self.versions_dir().join(id.path_segment())
    }

    /// `<root>/vibevm/versions/<kind>/<id>/<instance>` — one immutable
    /// distribution instance (PROP-019 §2.4, §2.15).
    pub fn instance_dir(&self, id: &VersionId, instance: u64) -> PathBuf {
        self.version_id_dir(id).join(instance.to_string())
    }

    /// The modern bundle's private executable directory.
    pub fn instance_bin_dir(&self, id: &VersionId, instance: u64) -> PathBuf {
        self.instance_dir(id, instance).join("bin")
    }

    /// The `vibe` binary inside a specific instance.
    pub fn binary_path(&self, id: &VersionId, instance: u64) -> PathBuf {
        let modern = self.instance_bin_dir(id, instance).join(BINARY_NAME);
        let legacy = self.instance_dir(id, instance).join(BINARY_NAME);
        if modern.exists() || !legacy.exists() {
            modern
        } else {
            legacy
        }
    }

    /// The companion binary in a modern bundle instance.
    pub fn index_binary_path(&self, id: &VersionId, instance: u64) -> PathBuf {
        self.instance_bin_dir(id, instance).join(INDEX_BINARY_NAME)
    }

    pub fn vwt_binary_path(&self, id: &VersionId, instance: u64) -> PathBuf {
        self.instance_bin_dir(id, instance).join(VWT_BINARY_NAME)
    }

    pub fn component_binary_path(
        &self,
        id: &VersionId,
        instance: u64,
        component: &vibe_publish::release_manifest::DistributionComponentName,
    ) -> PathBuf {
        if *component == vibe_publish::release_manifest::DistributionComponentName::Vibe {
            return self.binary_path(id, instance);
        }
        self.instance_bin_dir(id, instance)
            .join(component_basename(component))
    }

    #[cfg(test)]
    pub fn app_proxy_binary_path(&self, id: &VersionId, instance: u64) -> PathBuf {
        self.instance_bin_dir(id, instance)
            .join(APP_PROXY_BINARY_NAME)
    }
}

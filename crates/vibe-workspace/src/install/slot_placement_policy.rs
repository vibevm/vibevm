//! Invocation-local CAS policy. Storage configuration only selects the library.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS");
use std::path::{Path, PathBuf};
use vibe_core::{
    manifest::Manifest,
    storage::StorageConfig,
    user_config::{LinkingConfig, LinkingModeChoice},
};

#[derive(Debug, Clone)]
pub struct SlotPlacementPolicy {
    pub(super) store_root: PathBuf,
    pub(super) mode: Option<LinkingModeChoice>,
}

impl SlotPlacementPolicy {
    /// Resolve explicit choices without erasing the difference between absent and `auto`.
    pub fn resolve(
        root: &Path,
        manifest: &Manifest,
        cli: Option<LinkingModeChoice>,
        user: Option<LinkingModeChoice>,
    ) -> anyhow::Result<Self> {
        #[derive(Default, serde::Deserialize)]
        struct Local {
            #[serde(default)]
            linking: LinkingConfig,
        }
        let local = vibe_safefs::Project::open(root)?
            .read_file_bounded(".vibe/settings.local.toml", 1024 * 1024)?
            .map(|bytes| Ok::<Local, anyhow::Error>(toml::from_str(std::str::from_utf8(&bytes)?)?))
            .transpose()?
            .unwrap_or_default();
        let mode = cli
            .or(local.linking.mode)
            .or(manifest.linking.mode)
            .or(user);
        let config = vibe_core::settings::settings_dir()
            .map(|dir| StorageConfig::load_from_path(&dir.join("storage.toml")))
            .transpose()?
            .unwrap_or_default();
        let store = crate::vibedeps::cas::select_store_for_workspace(root, &config);
        Ok(Self {
            store_root: store.store_root,
            mode,
        })
    }
}

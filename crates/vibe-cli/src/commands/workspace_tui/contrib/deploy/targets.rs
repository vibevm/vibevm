//! Explicit destination bindings; redirects and remote aliases are never substitutes.
use super::{Manifest, Path, PublishTarget, RegistrySection};
use vibe_core::manifest::RegistryType;
use vibe_core::{GlobalRegistryConfig, RegistryLayers};

#[derive(Clone, PartialEq, Eq)]
pub(super) enum Destination {
    Spot(RegistrySection),
    Registry(RegistrySection),
}
impl Destination {
    pub fn is_spot(&self) -> bool {
        matches!(self, Self::Spot(_))
    }
    pub fn registry(&self) -> &RegistrySection {
        match self {
            Self::Spot(r) | Self::Registry(r) => r,
        }
    }
    pub fn label(&self) -> String {
        match self {
            Self::Spot(r) => format!("Spot: {}", r.name),
            Self::Registry(r) if r.effective_type() == RegistryType::Localdir => {
                format!("Local: {}", r.url)
            }
            Self::Registry(r) => format!("Git: {}", r.name),
        }
    }
}

pub(super) fn resolve(choice: &PublishTarget, root: &Path) -> Result<Destination, &'static str> {
    if !choice.is_safe() {
        return Err("Unsafe publish destination; edit its settings");
    }
    match choice {
        PublishTarget::Spot { alias } => {
            // Wave S's command reads only the global registry file. Do not silently
            // replace an independent alias with a default or a project-local alias.
            let path = vibe_core::settings::registry_config_path()
                .ok_or("Global Spot registry settings are unavailable")?;
            let user = GlobalRegistryConfig::load_from(&path)
                .map_err(|_| "Cannot read global Spot declarations")?;
            let reg = user.registries.into_iter().find(|r| r.name == *alias)
                .ok_or("Spot destination is not declared globally; configure this exact alias before deployment")?;
            if reg.checked_type().ok() != Some(RegistryType::Spot) {
                return Err("The selected Spot alias is not a Spot registry");
            }
            Ok(Destination::Spot(reg))
        }
        PublishTarget::Local { path } => {
            let path = root
                .join(path)
                .canonicalize()
                .map_err(|_| "Local registry directory does not exist")?;
            if !path.is_dir() {
                return Err("Local target must be a directory");
            }
            let url = path.to_str().ok_or("Local target is not a UTF-8 path")?;
            let registry = serde_json::from_value(serde_json::json!({
                "name": "contrib-local", "type": "localdir", "url": url
            }))
            .map_err(|_| "Invalid local registry target")?;
            Ok(Destination::Registry(registry))
        }
        PublishTarget::Git { alias } => {
            let user =
                GlobalRegistryConfig::load().map_err(|_| "Cannot read registry declarations")?;
            let project = Manifest::read(root.join("vibe.toml"))
                .map_err(|_| "Cannot read project registries")?;
            let local = GlobalRegistryConfig::load_project_local(root)
                .map_err(|_| "Cannot read local registry declarations")?;
            let site = vibe_core::site_profile::installed()
                .map_err(|_| "Cannot read site registries")?
                .map(|s| s.profile.registry_layer());
            let effective = RegistryLayers {
                local: Some(&local),
                project: Some(&project),
                user: &user,
                site: site.as_ref(),
            }
            .merge();
            let registry = effective
                .registries
                .into_iter()
                .find(|r| r.name == *alias)
                .ok_or("Git destination alias is not configured for this package")?;
            match registry
                .checked_type()
                .map_err(|_| "Invalid Git registry type")?
            {
                RegistryType::Git | RegistryType::Monorepo => Ok(Destination::Registry(registry)),
                _ => Err(
                    "Only generic Git and monorepo targets are supported by this deployment lane",
                ),
            }
        }
    }
}

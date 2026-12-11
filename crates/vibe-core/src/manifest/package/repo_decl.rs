specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-097#REPO-PROVIDER-PACKAGES");

use crate::manifest::RegistryType;
use crate::spot::SpotCarrier;
use serde::{Deserialize, Serialize};

/// One repository offered by a data-only package, not an installed registry row.
/// ```
/// use vibe_core::manifest::{RepoEntryDecl, RegistryType};
/// let row: RepoEntryDecl = toml::from_str("alias='work'\ntype='localdir'\nurl='./pkgs'").unwrap();
/// assert_eq!(row.registry_type, RegistryType::Localdir);
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RepoEntryDecl {
    pub alias: String,
    #[serde(rename = "type")]
    pub registry_type: RegistryType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carrier: Option<SpotCarrier>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub access_file: Option<String>,
}

impl RepoEntryDecl {
    pub(crate) fn validate(&self) -> Result<(), &'static str> {
        if self.alias.trim().is_empty() {
            return Err("repository.alias must not be empty");
        }
        if !matches!(
            self.registry_type,
            RegistryType::Monorepo
                | RegistryType::Github
                | RegistryType::Gitverse
                | RegistryType::Localdir
                | RegistryType::Spot
        ) {
            return Err("unsupported repository.type");
        }
        if self.registry_type != RegistryType::Spot
            && (self.access_file.is_some()
                || self.carrier.is_some()
                || self.depth.is_some()
                || self.repo_id.is_some())
        {
            return Err("Spot repository fields require type=spot");
        }
        if let Some(file) = &self.access_file {
            if self.carrier.is_some() {
                return Err("raw Spot cannot use an access_file");
            }
            if crate::manifest::declarant_path_component(file).is_err() {
                return Err("repository.access_file must be a single relative filename");
            }
        } else if self.url.as_deref().is_none_or(|url| url.trim().is_empty()) {
            return Err("repository requires url or Spot access_file");
        }
        if self.registry_type == RegistryType::Localdir
            && !crate::url_is_local(self.url.as_deref().unwrap_or_default())
        {
            return Err("localdir repository.url must be a local directory");
        }
        Ok(())
    }
}

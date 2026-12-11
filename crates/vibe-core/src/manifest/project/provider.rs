specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-097#REGISTRY-PROVIDED-BY-PROVENANCE");

use crate::package_ref::{Group, PackageName};
use serde::{Deserialize, Serialize};

/// The provider-specific fields of a URL-less registry row.
/// ```
/// use vibe_core::manifest::ProviderRegistryConfig;
/// let cfg: ProviderRegistryConfig = toml::from_str(r#"
/// provider_id='arcade'
/// namespace_group='org.arcade'
/// provider_package='org.example/store@1.2.3'
/// "#).unwrap();
/// assert_eq!(cfg.namespace_group.as_str(), "org.arcade");
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderRegistryConfig {
    pub provider_id: String,
    pub namespace_group: Group,
    pub provider_package: String,
}

pub(super) fn valid_coordinate(s: &str) -> bool {
    let Some((group, rest)) = s.split_once('/') else {
        return false;
    };
    let Some((name, version)) = rest.split_once('@') else {
        return false;
    };
    Group::parse(group).is_ok_and(|g| g.as_str() == group)
        && name
            .parse::<PackageName>()
            .is_ok_and(|n| n.as_ref() == name)
        && semver::Version::parse(version).is_ok()
}

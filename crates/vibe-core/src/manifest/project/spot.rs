use super::*;
use crate::spot::{SpotEndpointDecl, SpotRegistryConfig};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Raw {
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    provided_by: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    provider_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    provider_package: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    namespace_group: Option<crate::Group>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    r#type: Option<RegistryType>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    r#ref: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    naming: Option<NamingConvention>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "declared_registry_auth"
    )]
    auth: Option<AuthKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    token_env: Option<String>,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    index_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    registry: Option<SpotEndpointDecl>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    data: Option<SpotEndpointDecl>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    depth: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    account: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    repo_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    key_ref: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    carrier: Option<crate::spot::SpotCarrier>,
}
impl RegistrySection {
    /// Construct a Spot source without inventing a legacy Git URL.
    pub fn new_spot(name: impl Into<String>, config: SpotRegistryConfig) -> Self {
        let mut s = Self::new(name, "");
        s.r#type = Some(RegistryType::Spot);
        s.spot = Some(config);
        s
    }
}
impl TryFrom<Raw> for RegistrySection {
    type Error = &'static str;
    fn try_from(r: Raw) -> std::result::Result<Self, Self::Error> {
        if r.provided_by
            .as_deref()
            .is_some_and(|s| !super::provider::valid_coordinate(s))
        {
            return Err("provided_by requires <group>/<name>@<semver>");
        }
        let is_provider = r.r#type == Some(RegistryType::Provider);
        let provider = match (
            is_provider,
            r.provider_id,
            r.namespace_group,
            r.provider_package,
        ) {
            (true, Some(provider_id), Some(namespace_group), Some(provider_package))
                if super::provider::valid_coordinate(&provider_package)
                    && crate::manifest::PackageProviderDecl::valid_id(&provider_id) =>
            {
                Some(ProviderRegistryConfig {
                    provider_id,
                    namespace_group,
                    provider_package,
                })
            }
            (false, None, None, None) => None,
            _ => {
                return Err(
                    "type=provider requires provider_id, namespace_group and an exact provider_package; other types forbid them",
                );
            }
        };
        let spot = if r.r#type == Some(RegistryType::Spot) {
            if r.url.is_some()
                || r.r#ref.is_some()
                || r.naming.is_some()
                || r.auth.is_some()
                || r.token_env.is_some()
                || r.index_url.is_some()
            {
                return Err("Spot rejects legacy registry fields (PROP-086#SPOT-ENTRY)");
            }
            if r.carrier.is_some() && r.key_ref.is_some() {
                return Err("raw Spot repositories cannot have a key_ref (PROP-086#SPOT-ENTRY)");
            }
            let registry = r
                .registry
                .filter(|e| e.url.as_deref().is_some_and(|s| !s.trim().is_empty()))
                .ok_or("Spot requires registry.url (PROP-086#SPOT-ENTRY)")?;
            Some(SpotRegistryConfig {
                carrier: r.carrier,
                registry,
                data: r.data,
                depth: r.depth,
                account: r.account,
                repo_id: r.repo_id,
                key_ref: r.key_ref,
            })
        } else {
            if r.registry.is_some()
                || r.data.is_some()
                || r.depth.is_some()
                || r.account.is_some()
                || r.repo_id.is_some()
                || r.key_ref.is_some()
                || r.carrier.is_some()
            {
                return Err("nested Spot fields require type=spot (PROP-086#SPOT-ENTRY)");
            }
            if is_provider
                && (r.url.is_some()
                    || r.r#ref.is_some()
                    || r.naming.is_some()
                    || r.auth.is_some()
                    || r.token_env.is_some()
                    || r.index_url.is_some())
            {
                return Err("provider rejects Git registry fields");
            }
            if !is_provider && r.url.as_deref().is_none_or(|v| v.trim().is_empty()) {
                return Err("registry requires a nonempty url (PROP-086#SPOT-ENTRY)");
            }
            None
        };
        Ok(Self {
            spot,
            provided_by: r.provided_by,
            provider,
            name: r.name,
            r#type: r.r#type,
            url: r.url.unwrap_or_default(),
            r#ref: r.r#ref.unwrap_or_else(default_ref),
            naming: r.naming.unwrap_or_default(),
            auth: r.auth,
            token_env: r.token_env,
            enabled: r.enabled,
            index_url: r.index_url,
        })
    }
}
impl From<RegistrySection> for Raw {
    fn from(s: RegistrySection) -> Self {
        let legacy = !matches!(s.r#type, Some(RegistryType::Spot | RegistryType::Provider));
        let mut r = Self {
            name: s.name,
            provided_by: s.provided_by,
            provider_id: None,
            namespace_group: None,
            provider_package: None,
            r#type: s.r#type,
            url: legacy.then_some(s.url),
            r#ref: (legacy && !is_default_ref(&s.r#ref)).then_some(s.r#ref),
            naming: (legacy && !s.naming.is_default()).then_some(s.naming),
            auth: s.auth,
            token_env: s.token_env,
            enabled: s.enabled,
            index_url: s.index_url,
            registry: None,
            data: None,
            depth: None,
            account: None,
            repo_id: None,
            carrier: None,
            key_ref: None,
        };
        if let Some(p) = s.provider {
            r.provider_id = Some(p.provider_id);
            r.namespace_group = Some(p.namespace_group);
            r.provider_package = Some(p.provider_package);
        }
        if let Some(c) = s.spot {
            r.registry = Some(c.registry);
            r.data = c.data;
            r.depth = c.depth;
            r.account = c.account;
            r.repo_id = c.repo_id;
            r.key_ref = c.key_ref;
            r.carrier = c.carrier;
        }
        r
    }
}

//! Installed external package providers.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-097#EXTERNAL-PACKAGE-PROVIDER-PROTOCOL"
);
use serde::{Deserialize, Serialize};
use specmark::spec;
use vibe_core::Group;
mod ledger;
mod protocol;
mod registry_sync;
mod synthesize;
mod transport;
pub use ledger::*;
pub use protocol::{BoundProviderClient, ProviderInfo};
pub use registry_sync::{sync_installed_provider_registries, unregister_provider_registries};
#[derive(Debug, thiserror::Error)]
#[spec(
    documents = "spec://org.vibevm.core/vibevm/common/PROP-097#EXTERNAL-PACKAGE-PROVIDER-PROTOCOL"
)]
#[spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-097#EXTERNAL-PACKAGE-PROVIDER-PROTOCOL"
)]
pub enum ProviderError {
    #[error(
        "package `{query}` not found in provider `{provider_id}` (spec://org.vibevm.core/vibevm/common/PROP-097#EXTERNAL-PACKAGE-PROVIDER-PROTOCOL)"
    )]
    NotFound { provider_id: String, query: String },
    #[error(
        "provider `{provider_id}` uses unsupported transport `{transport}` (spec://org.vibevm.core/vibevm/common/PROP-097#EXTERNAL-PACKAGE-PROVIDER-PROTOCOL)"
    )]
    UnsupportedTransport {
        provider_id: String,
        transport: String,
    },
    #[error(
        "provider `{provider_id}` is unavailable in offline mode (spec://org.vibevm.core/vibevm/common/PROP-097#EXTERNAL-PACKAGE-PROVIDER-PROTOCOL)"
    )]
    Offline { provider_id: String },
    #[error(
        "provider `{provider_id}` is disabled (spec://org.vibevm.core/vibevm/common/PROP-097#EXTERNAL-PACKAGE-PROVIDER-PROTOCOL)"
    )]
    Disabled { provider_id: String },
    #[error(
        "provider `{provider_id}` cannot be uninstalled while dependent packages remain: {dependents:?} (spec://org.vibevm.core/vibevm/common/PROP-097#EXTERNAL-PACKAGE-PROVIDER-PROTOCOL)"
    )]
    HasDependents {
        provider_id: String,
        dependents: Vec<String>,
    },
    #[error(
        "provider `{provider_id}` failed: {message} (spec://org.vibevm.core/vibevm/common/PROP-097#EXTERNAL-PACKAGE-PROVIDER-PROTOCOL)"
    )]
    Operational {
        provider_id: String,
        message: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[spec(
    documents = "spec://org.vibevm.core/vibevm/common/PROP-097#EXTERNAL-PACKAGE-PROVIDER-PROTOCOL"
)]
pub struct ProviderSearchHit {
    pub external_id: String,
    pub group: Group,
    pub name: String,
    pub version: semver::Version,
    pub title: Option<String>,
    pub description: Option<String>,
    pub keywords: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[spec(
    documents = "spec://org.vibevm.core/vibevm/common/PROP-097#EXTERNAL-PACKAGE-PROVIDER-PROTOCOL"
)]
pub struct ProviderCommandSpec {
    pub name: String,
    pub executable: String, // "$app_root/<rel>" or "command:python3" | "command:python" | "command:sh" | "command:node"
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub gui: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[spec(
    documents = "spec://org.vibevm.core/vibevm/common/PROP-097#EXTERNAL-PACKAGE-PROVIDER-PROTOCOL"
)]
pub struct ProviderResolvedItem {
    pub provider_id: String,
    pub provider_package: String,
    pub namespace_group: Group,
    pub external_id: String,
    pub name: String,
    pub version: semver::Version,
    pub title: Option<String>,
    pub description: Option<String>,
    pub license: Option<String>,
    pub commands: Vec<ProviderCommandSpec>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[spec(
    documents = "spec://org.vibevm.core/vibevm/common/PROP-097#EXTERNAL-PACKAGE-PROVIDER-PROTOCOL"
)]
pub struct ProviderProgressEvent {
    pub message: String,
    pub bytes: Option<u64>,
    pub total: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[spec(
    documents = "spec://org.vibevm.core/vibevm/common/PROP-097#EXTERNAL-PACKAGE-PROVIDER-PROTOCOL"
)]
pub struct ProviderInstallationRecord {
    pub installation_key: String, // "<namespace_group>/<name>@<version>"
    pub provider_id: String,
    pub provider_package: String, // owning provider app key "<group>/<name>@<version>"
    pub external_id: String,
    pub namespace_group: Group,
    pub name: String,
    pub version: semver::Version,
}
impl ProviderError {
    fn op(id: &str, message: impl ToString) -> Self {
        Self::Operational {
            provider_id: id.into(),
            message: message.to_string(),
        }
    }
}

specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-097#EXTERNAL-PACKAGE-PROVIDER-PROTOCOL"
);

use crate::{Group, PackageKind};
use serde::{Deserialize, Serialize};

/// An application's declaration of an external package ecosystem.
/// ```
/// use vibe_core::manifest::PackageProviderDecl;
/// let provider: PackageProviderDecl = toml::from_str(r#"
/// id='arcade'
/// title='Arcade'
/// namespace_group='org.arcade'
/// protocol='vibe-pkg-provider/1'
/// transport={ kind='cli', launcher='store' }
/// "#).unwrap();
/// assert_eq!(provider.id, "arcade");
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackageProviderDecl {
    pub id: String,
    pub title: String,
    pub namespace_group: Group,
    pub protocol: String,
    #[serde(default)]
    pub capabilities: Vec<String>,
    pub transport: ProviderTransportDecl,
}

/// A CLI launcher binding, or a reserved network transport declaration.
/// ```
/// use vibe_core::manifest::ProviderTransportDecl;
/// let transport: ProviderTransportDecl = toml::from_str("kind='cli'\nlauncher='store'").unwrap();
/// assert_eq!(transport, ProviderTransportDecl::Cli { launcher: "store".into() });
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum ProviderTransportDecl {
    Cli { launcher: String },
    Http { url: String },
    Grpc { endpoint: String },
}

impl PackageProviderDecl {
    pub(crate) fn valid_id(id: &str) -> bool {
        (2..=32).contains(&id.len())
            && id.as_bytes()[0].is_ascii_lowercase()
            && !id.ends_with('-')
            && id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            && id.parse::<PackageKind>().is_err()
            && !matches!(
                id,
                "default" | "vibespecs" | "http" | "https" | "file" | "git" | "spot" | "tg"
            )
    }
}

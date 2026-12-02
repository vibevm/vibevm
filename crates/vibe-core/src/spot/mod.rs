//! Declarations for explicitly configured Spot repositories.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-ENTRY");
mod access;
pub use access::{SpotAccessFile, SpotSecret};
use serde::{Deserialize, Serialize};
use std::fmt;

/// Registry or data transport, independent of the other endpoint.
#[specmark::spec(
    documents = "spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-ENTRY"
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SpotTransportKind {
    Telegram,
    Torrent,
}
impl<'de> Deserialize<'de> for SpotTransportKind {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        match String::deserialize(d)?.to_ascii_lowercase().as_str() {
            "telegram" => Ok(Self::Telegram),
            "torrent" => Ok(Self::Torrent),
            _ => Err(serde::de::Error::custom("unsupported Spot transport")),
        }
    }
}
/// An endpoint can inherit the registry URL when used for data.
#[specmark::spec(
    documents = "spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-ENTRY"
)]
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct SpotEndpointDecl {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r#type: Option<SpotTransportKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}
impl fmt::Debug for SpotEndpointDecl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SpotEndpointDecl")
            .field("type", &self.r#type)
            .field("url", &self.url.as_ref().map(|_| "[REDACTED]"))
            .finish()
    }
}
/// The explicit bare-archive carrier. Legacy PNG repositories omit this field.
/// ```
/// use vibe_core::spot::SpotCarrier;
/// let carrier: SpotCarrier = serde_json::from_str(r#""raw""#)?;
/// assert_eq!(carrier, SpotCarrier::Raw);
/// # Ok::<(), serde_json::Error>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SpotCarrier {
    Raw,
}
/// Nested Spot configuration; absent depth and account remain absent on disk.
#[specmark::spec(
    documents = "spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-ENTRY"
)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpotRegistryConfig {
    pub carrier: Option<SpotCarrier>,
    pub registry: SpotEndpointDecl,
    pub data: Option<SpotEndpointDecl>,
    pub depth: Option<u32>,
    pub account: Option<String>,
    pub repo_id: Option<String>,
    pub key_ref: Option<String>,
}
impl SpotRegistryConfig {
    /// Maximum visible messages; zero means all accessible history.
    pub fn effective_depth(&self) -> u32 {
        self.depth.unwrap_or(20)
    }
}
/// Recognize private invite links even in their conventional scheme-less spelling.
pub fn is_private_telegram_invite_url(raw: &str) -> bool {
    let s = raw.trim();
    let full = if s.contains("://") {
        s.to_owned()
    } else {
        format!("https://{s}")
    };
    url::Url::parse(&full).is_ok_and(|u| match (u.scheme(), u.host_str()) {
        ("tg", Some("join")) => true,
        (_, Some("t.me" | "telegram.me")) => {
            u.path().starts_with("/+") || u.path().starts_with("/joinchat/")
        }
        _ => false,
    })
}
/// Hide invite tokens when displaying a route.
pub fn redact_spot_url(raw: &str) -> String {
    if is_private_telegram_invite_url(raw) {
        "[REDACTED]".into()
    } else {
        raw.into()
    }
}

#[cfg(test)]
mod raw_carrier_tests {
    use crate::manifest::RegistrySection;
    #[test]
    fn spot_carrier_roundtrip_and_exclusion() {
        let plain = "name='demo'\ntype='spot'\n[registry]\nurl='https://t.me/example'\n";
        let r: RegistrySection = toml::from_str(plain).unwrap();
        assert!(!toml::to_string(&r).unwrap().contains("carrier"));
        let raw = plain.replace("[registry]", "carrier='raw'\n[registry]");
        let r: RegistrySection = toml::from_str(&raw).unwrap();
        assert!(toml::to_string(&r).unwrap().contains("carrier = \"raw\""));
        assert!(
            toml::from_str::<RegistrySection>(
                &raw.replace("[registry]", "key_ref='key'\n[registry]")
            )
            .is_err()
        );
    }
}

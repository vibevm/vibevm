use super::*;
use crate::manifest::RegistrySection;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use std::{
    fs,
    io::{self, Write},
    path::Path,
};

/// Explicit access-file secret. Formatting never discloses its bytes.
#[specmark::spec(
    documents = "spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-ACCESS"
)]
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SpotSecret(pub String);
impl fmt::Display for SpotSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}
impl fmt::Debug for SpotSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}
/// Portable decryption access, separate from Telegram login and publication rights.
#[specmark::spec(
    documents = "spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-ACCESS"
)]
#[derive(Clone, Serialize)]
pub struct SpotAccessFile {
    pub schema: u32,
    pub protocol: String,
    pub repo_id: String,
    pub registry: SpotEndpointDecl,
    pub key_b64: SpotSecret,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<SpotEndpointDecl>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub invite: Option<SpotSecret>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub depth: Option<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub required_features: Vec<String>,
}
impl fmt::Debug for SpotAccessFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SpotAccessFile([REDACTED])")
    }
}
impl fmt::Display for SpotAccessFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}
#[derive(Deserialize)]
struct Wire {
    schema: u32,
    protocol: String,
    repo_id: String,
    registry: SpotEndpointDecl,
    key_b64: SpotSecret,
    name: Option<String>,
    data: Option<SpotEndpointDecl>,
    invite: Option<SpotSecret>,
    depth: Option<u32>,
    #[serde(default)]
    required_features: Vec<String>,
}
impl<'de> Deserialize<'de> for SpotAccessFile {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let value = serde_json::Value::deserialize(d)?;
        if forbidden(&value) {
            return Err(D::Error::custom(
                "forbidden credential field in access file",
            ));
        }
        let w: Wire = serde_json::from_value(value)
            .map_err(|_| D::Error::custom("invalid Spot access file"))?;
        let a = Self {
            schema: w.schema,
            protocol: w.protocol,
            repo_id: w.repo_id,
            registry: w.registry,
            key_b64: w.key_b64,
            name: w.name,
            data: w.data,
            invite: w.invite,
            depth: w.depth,
            required_features: w.required_features,
        };
        a.validate().map_err(D::Error::custom)?;
        Ok(a)
    }
}
fn forbidden(v: &serde_json::Value) -> bool {
    match v {
        serde_json::Value::Object(o) => o.iter().any(|(k, v)| {
            matches!(
                k.as_str(),
                "session"
                    | "telegram_session"
                    | "auth_key"
                    | "phone"
                    | "code"
                    | "password"
                    | "publish_key"
                    | "publishers"
            ) || forbidden(v)
        }),
        serde_json::Value::Array(a) => a.iter().any(forbidden),
        _ => false,
    }
}
impl SpotAccessFile {
    /// Validate without echoing input, including in error messages.
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.schema != 1
            || self.protocol != "vibe-spot-access/1"
            || self.repo_id.is_empty()
            || !self
                .repo_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            || self
                .registry
                .url
                .as_deref()
                .is_none_or(|u| u.trim().is_empty())
            || !self.required_features.is_empty()
            || !STANDARD
                .decode(&self.key_b64.0)
                .is_ok_and(|b| b.len() == 32)
        {
            return Err("invalid or unsupported Spot access file");
        }
        Ok(())
    }
    /// Import only references to local secrets, including for private data endpoints.
    pub fn to_registry_entry(
        &self,
        alias: &str,
        key_ref: &str,
        local_locator_ref: &str,
    ) -> RegistrySection {
        let clean = |mut e: SpotEndpointDecl| {
            let torrent = e.r#type == Some(SpotTransportKind::Torrent)
                || (e.r#type.is_none()
                    && e.url.as_deref().is_some_and(|url| {
                        url.starts_with("magnet:")
                            || url.starts_with("udp://")
                            || url.starts_with("spot://torrent/")
                            || (url.starts_with("https://")
                                && url
                                    .split('?')
                                    .next()
                                    .is_some_and(|p| p.ends_with(".torrent")))
                    }));
            if e.url.as_deref().is_some_and(is_private_telegram_invite_url)
                || (self.invite.is_some() && !torrent)
            {
                e.url = Some(local_locator_ref.into());
            }
            e
        };
        RegistrySection::new_spot(
            alias,
            SpotRegistryConfig {
                carrier: None,
                registry: clean(self.registry.clone()),
                data: self.data.clone().map(clean),
                depth: self.depth,
                account: None,
                repo_id: Some(self.repo_id.clone()),
                key_ref: Some(key_ref.into()),
            },
        )
    }
    /// Publish an explicit export atomically from a private sibling file.
    pub fn write_private_file(&self, path: &Path) -> io::Result<()> {
        self.validate().map_err(io::Error::other)?;
        let parent = path.parent().unwrap_or(Path::new("."));
        static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let id = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let temp = parent.join(format!(".spot-access-{}-{id}.tmp", std::process::id()));
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts.open(&temp)?;
        let result = (|| {
            serde_json::to_writer_pretty(&mut file, self)?;
            file.write_all(b"\n")?;
            file.sync_all()?;
            drop(file);
            fs::rename(&temp, path)
        })();
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result
    }
}

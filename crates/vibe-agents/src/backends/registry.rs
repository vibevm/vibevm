#![deny(unsafe_code)]
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io;

pub const CATALOG: &str = "https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json";
pub fn target() -> String {
    let os = if cfg!(target_os = "macos") {
        "darwin"
    } else {
        std::env::consts::OS
    };
    let suffix = if cfg!(all(target_os = "linux", target_env = "musl")) {
        "-musl"
    } else {
        ""
    };
    format!("{os}-{}{suffix}", std::env::consts::ARCH)
}
fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstallPlan {
    pub agent: String,
    pub version: String,
    pub platform: String,
    pub archive: String,
    pub sha256: Option<String>,
}
pub enum Consent<'a> {
    Decline,
    Install,
    ConfirmMissingChecksum,
    Apply(&'a str),
}
impl InstallPlan {
    pub fn hash(&self) -> String {
        digest(
            json!([
                self.agent,
                self.version,
                self.platform,
                self.archive,
                self.sha256
            ])
            .to_string()
            .as_bytes(),
        )
    }
    pub fn warning(&self, ru: bool) -> Option<&'static str> {
        self.sha256.is_none().then_some(if ru {
            "нет контрольной суммы в каталоге"
        } else {
            "no checksum in catalog"
        })
    }
    /// Hand only verified bytes to the host installer. No provider-supplied command runs here.
    pub fn install(
        &self,
        consent: Consent<'_>,
        download: impl FnOnce(&str) -> io::Result<Vec<u8>>,
        activate: impl FnOnce(&[u8], &str) -> io::Result<()>,
    ) -> io::Result<()> {
        let allowed = match consent {
            Consent::Decline => false,
            Consent::Install => self.sha256.is_some(),
            Consent::ConfirmMissingChecksum => self.sha256.is_none(),
            Consent::Apply(hash) => hash == self.hash(),
        };
        if !allowed || !self.archive.starts_with("https://") {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let bytes = download(&self.archive)?;
        let actual = digest(&bytes);
        if self
            .sha256
            .as_ref()
            .is_some_and(|expected| expected != &actual)
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        activate(&bytes, &actual)
    }
}
pub fn parse(bytes: &[u8]) -> io::Result<Vec<InstallPlan>> {
    let doc: Value = serde_json::from_slice(bytes)?;
    let entries = doc["agents"]
        .as_array()
        .or_else(|| doc.as_array())
        .ok_or(io::ErrorKind::InvalidData)?;
    let mut plans = vec![];
    for entry in entries {
        let (Some(agent), Some(version), Some(bins)) = (
            entry["id"].as_str(),
            entry["version"].as_str(),
            entry["distribution"]["binary"].as_object(),
        ) else {
            continue;
        };
        if agent.is_empty() || version.is_empty() {
            continue;
        }
        for (platform, bin) in bins {
            let Some(url) = bin["archive"]
                .as_str()
                .filter(|s| s.starts_with("https://"))
            else {
                continue;
            };
            let sha256 = match bin.get("sha256").or_else(|| bin.get("checksum")) {
                None => None,
                Some(Value::String(s))
                    if s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()) =>
                {
                    Some(s.to_ascii_lowercase())
                }
                _ => continue,
            };
            plans.push(InstallPlan {
                agent: agent.into(),
                version: version.into(),
                platform: platform.clone(),
                archive: url.into(),
                sha256,
            })
        }
    }
    Ok(plans)
}
#[derive(Default)]
pub struct Cache {
    attempt: Option<u64>,
    plans: Option<Vec<InstallPlan>>,
}
impl Cache {
    pub fn lookup(
        &mut self,
        now_ms: u64,
        fetch: impl FnOnce(&str) -> io::Result<(u16, Vec<u8>)>,
    ) -> io::Result<&[InstallPlan]> {
        if self
            .attempt
            .is_none_or(|t| now_ms.saturating_sub(t) >= 3_600_000)
        {
            self.attempt = Some(now_ms);
            match fetch(CATALOG) {
                Ok((200..=299, bytes)) => {
                    if let Ok(plans) = parse(&bytes) {
                        self.plans = Some(plans)
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => return Err(e),
                _ => {}
            }
        }
        self.plans.as_deref().ok_or(io::ErrorKind::NotFound.into())
    }
}

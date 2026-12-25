#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A04-hooks#transport");
pub mod server;
pub mod spool;
mod wire;
use crate::Tier1Agent;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Write},
    path::Path,
};
use subtle::ConstantTimeEq;
pub const LIMIT: usize = 1_048_576;
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Envelope {
    #[serde(rename = "slot_key")]
    pub pane_key: String,
    #[serde(default)]
    pub tab_id: String,
    #[serde(rename = "run_token")]
    pub launch_token: String,
    pub provider: Tier1Agent,
    #[serde(default)]
    #[serde(rename = "process_info")]
    pub agent_process: Option<Identity>,
    pub payload: serde_json::Value,
    #[serde(default)]
    pub notify: bool,
    #[serde(default)]
    pub is_replay: bool,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Identity {
    pub pid: u32,
    pub platform: String,
    pub start_time: String,
}
impl Envelope {
    pub fn valid(&self) -> bool {
        let Some((tab, leaf)) = self.pane_key.split_once(':') else {
            return false;
        };
        !tab.is_empty()
            && !leaf.is_empty()
            && !leaf.contains(':')
            && !self.pane_key.chars().any(char::is_control)
            && self.pane_key.encode_utf16().count() <= 200
            && (self.tab_id.is_empty() || tab == self.tab_id)
            && !self.launch_token.is_empty()
            && self.payload.is_object()
            && !(self.provider == Tier1Agent::Claude
                && self.payload["session_id"]
                    .as_str()
                    .is_some_and(|s| s.trim().starts_with("ses_")))
    }
}
fn matches_secret(a: &str, b: &str) -> bool {
    bool::from(Sha256::digest(a).ct_eq(&Sha256::digest(b)))
}
fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}
fn regular(path: &Path) -> io::Result<()> {
    for p in path.ancestors().filter(|p| !p.as_os_str().is_empty()) {
        #[cfg(target_os = "macos")]
        if p == Path::new("/tmp") || p == Path::new("/var") {
            continue;
        }
        match fs::symlink_metadata(p) {
            Ok(m) if m.is_symlink() || p == path && !m.is_file() => return Err(invalid()),
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    Ok(())
}
fn atomic(path: &Path, data: &[u8]) -> io::Result<()> {
    regular(path)?;
    let mut f = tempfile::NamedTempFile::new_in(path.parent().ok_or_else(invalid)?)?;
    f.write_all(data)?;
    if let Ok(m) = fs::metadata(path) {
        f.as_file().set_permissions(m.permissions())?;
    }
    f.as_file().sync_all()?;
    f.persist(path)?;
    Ok(())
}
fn private_dir(dir: &Path) -> io::Result<()> {
    regular(&dir.join(".guard"))?;
    fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

pub mod normalize;
mod providers;

mod config;
pub mod installer;
pub mod win_hook;

#[cfg(test)]
mod scenarios;
#[cfg(test)]
mod tests;

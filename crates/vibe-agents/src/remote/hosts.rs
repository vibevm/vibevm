#![deny(unsafe_code)]
use super::{Caller, Refusal};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::{collections::BTreeSet, io, path::Path};

/// Pass the validated hosts.json snapshot. On read migrate its default once;
/// on explicit edits publish the new selection (None means this computer).
pub fn active_runtime(
    path: &Path,
    hosts: &BTreeSet<String>,
    default: &mut Option<String>,
    publish: bool,
) -> io::Result<()> {
    use crate::browser::session::policy::{load, section, update};
    const KEY: &str = "active_runtime_environment";
    let marker = path.with_file_name("active-runtime.migrated");
    let selected = |root: &toml::Table| -> io::Result<Option<String>> {
        let Some(value) = root.get("agents").and_then(|a| a.get("remote")?.get(KEY)) else {
            return Ok(None);
        };
        let name = value
            .as_str()
            .filter(|n| hosts.contains(*n))
            .ok_or(io::ErrorKind::InvalidData)?;
        Ok(Some(name.to_owned()))
    };
    if path.is_symlink() || marker.is_symlink() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    if !publish && marker.try_exists()? {
        *default = selected(&load(path)?)?;
        return Ok(());
    }
    let root = update(path, |root| {
        if !publish && (marker.try_exists()? || selected(root)?.is_some()) {
            return Ok(());
        }
        let remote = section(section(root, "agents")?, "remote")?;
        if let Some(name) = default.as_ref() {
            if !hosts.contains(name) {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            remote.insert(KEY.into(), toml::Value::String(name.clone()));
        } else {
            remote.remove(KEY);
        }
        Ok(())
    })?;
    if let Err(e) = std::fs::File::create_new(marker)
        && e.kind() != io::ErrorKind::AlreadyExists
    {
        return Err(e);
    }
    *default = selected(&root)?;
    Ok(())
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Health {
    Available,
    Connecting,
    Blocked,
    Disconnected,
}
impl Health {
    pub fn word(self, ru: bool) -> &'static str {
        let pair = match self {
            Self::Available => ["available", "доступен"],
            Self::Connecting => ["connecting", "подключается"],
            Self::Blocked => ["blocked", "заблокирован"],
            Self::Disconnected => ["disconnected", "отключён"],
        };
        pair[ru as usize]
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attempt {
    host: String,
    epoch: u64,
    generation: u64,
}
impl Attempt {
    pub fn host(&self) -> &str {
        &self.host
    }
}
struct Entry {
    attempt: Attempt,
    health: Health,
    since: Option<u16>,
    build: Option<String>,
}
#[derive(Default)]
pub struct Catalog {
    entries: BTreeMap<String, Entry>,
    generation: u64,
    epoch: u64,
}
impl Catalog {
    pub fn replace_provider(&mut self) -> Result<(), Refusal> {
        self.epoch = self.epoch.checked_add(1).ok_or(Refusal::Closed)?;
        for e in self.entries.values_mut() {
            if e.health != Health::Blocked {
                e.health = Health::Disconnected;
            }
        }
        Ok(())
    }
    pub fn begin(&mut self, host: &str) -> Result<Attempt, Refusal> {
        if host.trim().is_empty() || host.chars().any(char::is_control) {
            return Err(Refusal::Invalid);
        }
        if self.health(host) == Health::Blocked {
            return Err(Refusal::Locked);
        }
        self.generation = self.generation.checked_add(1).ok_or(Refusal::Closed)?;
        let attempt = Attempt {
            host: host.into(),
            epoch: self.epoch,
            generation: self.generation,
        };
        let since = self.entries.get(host).and_then(|e| e.since);
        self.entries.insert(
            host.into(),
            Entry {
                attempt: attempt.clone(),
                health: Health::Connecting,
                since,
                build: None,
            },
        );
        Ok(attempt)
    }
    pub fn health(&self, host: &str) -> Health {
        self.entries
            .get(host)
            .map_or(Health::Disconnected, |e| e.health)
    }
    pub fn check(&self, a: &Attempt) -> Result<(), Refusal> {
        if a.epoch != self.epoch || self.entries.get(&a.host).is_none_or(|e| e.attempt != *a) {
            return Err(Refusal::Superseded);
        }
        match self.health(&a.host) {
            Health::Blocked => Err(Refusal::Locked),
            Health::Disconnected => Err(Refusal::Offline),
            _ => Ok(()),
        }
    }
    pub fn ready(&self, a: &Attempt) -> Result<(), Refusal> {
        self.check(a)?;
        if self.health(&a.host) != Health::Available {
            return Err(Refusal::Offline);
        }
        Ok(())
    }
    pub fn finish(
        &mut self,
        a: &Attempt,
        client: &str,
        server: &str,
        locked: bool,
    ) -> Result<(), Refusal> {
        self.check(a)?;
        let e = self.entries.get_mut(&a.host).unwrap();
        if e.health != Health::Connecting {
            return Err(Refusal::Superseded);
        }
        if locked {
            e.health = Health::Blocked;
            return Err(Refusal::Locked);
        }
        if client.is_empty() || client != server {
            e.health = Health::Disconnected;
            return Err(Refusal::BuildMismatch);
        }
        e.health = Health::Available;
        e.since = None;
        e.build = Some(server.into());
        Ok(())
    }
    pub fn lost(&mut self, a: &Attempt, minute_of_day: u16) -> Result<(), Refusal> {
        self.check(a)?;
        if minute_of_day >= 1440 {
            return Err(Refusal::Invalid);
        }
        let e = self.entries.get_mut(&a.host).unwrap();
        e.health = Health::Disconnected;
        e.since.get_or_insert(minute_of_day);
        Ok(())
    }
    pub fn disconnect(&mut self, host: &str) -> Result<(), Refusal> {
        if self.health(host) == Health::Blocked {
            return Err(Refusal::Locked);
        }
        self.entries.remove(host);
        Ok(())
    }
    pub fn unreachable(&self, host: &str, ru: bool) -> Option<(String, &'static str)> {
        let t = self.entries.get(host)?.since?;
        let (label, mark) = if ru {
            ("нет связи с", "последнее известное")
        } else {
            ("unreachable since", "last known")
        };
        Some((
            format!("{host} — {label} {:02}:{:02}", t / 60, t % 60),
            mark,
        ))
    }
    pub fn migration(
        &self,
        caller: Caller,
        source: &Attempt,
        target: &Attempt,
        preflight: Preflight,
        manifest: &[u8],
        digest: [u8; 32],
    ) -> Result<Migration, Refusal> {
        caller.person()?;
        self.ready(source)?;
        self.ready(target)?;
        if self.entries[&source.host].build != self.entries[&target.host].build {
            return Err(Refusal::BuildMismatch);
        }
        if preflight != Preflight::Drained {
            return Err(Refusal::Occupied);
        }
        let plan: Migration = serde_json::from_slice(manifest).map_err(|_| Refusal::Invalid)?;
        if source.host == target.host
            || plan.source != source.host
            || plan.target != target.host
            || plan.workspace.trim().is_empty()
        {
            return Err(Refusal::Invalid);
        }
        let canonical = serde_json::to_vec(&plan).map_err(|_| Refusal::Invalid)?;
        if Sha256::digest(canonical)[..] != digest {
            return Err(Refusal::DigestMismatch);
        }
        Ok(plan)
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum Preflight {
    Drained,
    ActiveAutomation,
    Leases,
    Repositories,
    Forwards,
    Unverified,
    OtherOwner,
}
#[derive(serde::Deserialize, serde::Serialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Migration {
    pub source: String,
    pub target: String,
    pub workspace: String,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Bootstrap {
    Install,
    Upgrade,
    Ready,
    UpdateClient,
}
pub fn bootstrap(
    caller: Caller,
    client: u64,
    server: Option<u64>,
    artifact: &[u8],
    digest: [u8; 32],
) -> Result<Bootstrap, Refusal> {
    match server {
        Some(v) if v == client => Ok(Bootstrap::Ready),
        Some(v) if v > client => Ok(Bootstrap::UpdateClient),
        _ => {
            caller.person()?;
            if artifact.is_empty() || Sha256::digest(artifact)[..] != digest {
                return Err(Refusal::DigestMismatch);
            }
            Ok(if server.is_none() {
                Bootstrap::Install
            } else {
                Bootstrap::Upgrade
            })
        }
    }
}

#[test]
fn canonical_health_words() {
    for (status, en, ru) in [
        (Health::Available, "available", "доступен"),
        (Health::Connecting, "connecting", "подключается"),
        (Health::Blocked, "blocked", "заблокирован"),
        (Health::Disconnected, "disconnected", "отключён"),
    ] {
        assert_eq!(status.word(false), en);
        assert_eq!(status.word(true), ru);
    }
}

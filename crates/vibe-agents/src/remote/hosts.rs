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
    sync_selection(path, hosts, default, publish, !path.try_exists()?)
}

pub(crate) fn sync_selection(
    path: &Path,
    hosts: &BTreeSet<String>,
    default: &mut Option<String>,
    publish: bool,
    legacy: bool,
) -> io::Result<()> {
    use crate::browser::session::policy::{load, section, update};
    const KEY: &str = "active_runtime_environment";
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
    if path.is_symlink() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    if !publish && (!legacy || default.is_none()) {
        *default = selected(&load(path)?)?;
        return Ok(());
    }
    let root = update(path, |root| {
        if !publish && selected(root)?.is_some() {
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

/// Serialize private state changes across processes; always read after locking.
pub(super) fn private_update<T>(
    dir: &Path,
    file: &str,
    change: impl FnOnce(Option<&[u8]>) -> Result<(T, Option<Vec<u8>>), Refusal>,
) -> Result<T, Refusal> {
    use std::{fs, io::Write};
    let path = dir.join(file);
    let lock = dir.join(format!("{file}.lock"));
    if !dir.is_absolute() || !dir.is_dir() || dir.is_symlink() || lock.is_symlink() {
        return Err(Refusal::Storage);
    }
    let mut options = fs::OpenOptions::new();
    options.create(true).truncate(false).read(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let guard = options.open(lock).map_err(|_| Refusal::Storage)?;
    guard.lock().map_err(|_| Refusal::Storage)?;
    if path.is_symlink() {
        return Err(Refusal::Storage);
    }
    let bytes = match fs::read(&path) {
        Ok(data) => Some(data),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(_) => return Err(Refusal::Storage),
    };
    let (result, update) = change(bytes.as_deref())?;
    if let Some(data) = update {
        let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|_| Refusal::Storage)?;
        tmp.write_all(&data).map_err(|_| Refusal::Storage)?;
        tmp.as_file().sync_all().map_err(|_| Refusal::Storage)?;
        tmp.persist(path).map_err(|_| Refusal::Storage)?;
    }
    Ok(result)
}

/// The private seed and installation ID share one commit point. Never export
/// the clone marker or use the OS machine ID as an installation ID.
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Installation {
    pub id: [u8; 32],
    pub(super) seed: [u8; 32],
    marker_hash: Option<[u8; 32]>,
}
impl Installation {
    pub fn open(dir: &Path) -> Result<Self, Refusal> {
        let marker = std::env::var_os("VIBE_CLONE_IDENTITY_MARKER");
        Self::load(
            dir,
            marker.as_deref().map(std::ffi::OsStr::as_encoded_bytes),
        )
    }
    pub(super) fn load(dir: &Path, marker: Option<&[u8]>) -> Result<Self, Refusal> {
        let marker_hash = marker
            .filter(|m| !m.is_empty())
            .map(|m| Sha256::digest(m).into());
        private_update(dir, "installation.json", |bytes| {
            if let Some(bytes) = bytes {
                let saved: Self = serde_json::from_slice(bytes).map_err(|_| Refusal::Storage)?;
                if marker_hash.is_none() || saved.marker_hash == marker_hash {
                    return Ok((saved, None));
                }
            }
            let next = Self {
                id: super::random()?,
                seed: super::random()?,
                marker_hash,
            };
            let data = serde_json::to_vec(&next).map_err(|_| Refusal::Storage)?;
            Ok((next, Some(data)))
        })
    }
}

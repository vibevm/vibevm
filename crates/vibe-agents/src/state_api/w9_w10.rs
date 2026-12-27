#![deny(unsafe_code)]
//! Shared local person-console host operations. Network I/O is explicit, never part of listing.
use crate::{
    automations::{Checked, atomic},
    remote::{
        Caller::Person,
        hosts::{Attempt, Catalog},
        ssh,
        ssh_keys::{self, Key, KeyStore, Trust},
    },
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};

pub(crate) const METHODS: &[&str] = &[
    "remote.hosts.list",
    "remote.hosts.add",
    "remote.hosts.remove",
    "remote.hosts.default_set",
    "remote.hosts.test",
    "remote.ssh.plan",
    "remote.ssh.startup",
    "remote.wsl.startup",
    "remote.emulator.plan",
    "remote.ssh.trust",
    "remote.ssh.forget",
    "remote.wsl.list",
    "remote.vm.status",
    "remote.pair.create",
    "remote.pair.verify",
    "remote.pair.revoke",
    "remote.relay.status",
    "automations.list",
    "automations.toggle",
    "automations.run_now",
    "automations.waits.list",
    "automations.waits.add",
    "automations.tick",
    "automations.webhook.verify",
    "automations.pause_status",
    "bots.list",
    "bots.create",
    "bots.bind_session",
    "bots.sleep",
    "bots.wake",
    "bots.send_mail",
    "bots.memory.list",
    "bots.memory.forget",
    "bots.memory.undo",
    "bots.delete",
];

pub(crate) fn private(dir: &Path) -> io::Result<()> {
    if dir.is_symlink() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}
mod endpoint;
use endpoint::Endpoint;
fn valid(host: &str) -> bool {
    Endpoint::parse(host).is_ok()
}
#[derive(Default, Serialize, Deserialize)]
struct Saved {
    hosts: BTreeSet<String>,
    #[serde(skip_serializing)]
    default: Option<String>,
}
impl Saved {
    fn lock(dir: &Path) -> io::Result<fs::File> {
        if !dir.exists() {
            private(dir)?;
        }
        let lock = dir.join("hosts.lock");
        if lock.is_symlink() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut options = fs::OpenOptions::new();
        options.create(true).truncate(false).read(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let guard = options.open(lock)?;
        guard.lock()?;
        Ok(guard)
    }
    fn load(dir: &Path) -> io::Result<Self> {
        let _guard = Self::lock(dir)?;
        Self::load_locked(dir)
    }
    fn load_locked(dir: &Path) -> io::Result<Self> {
        let path = dir.join("hosts.json");
        if path.is_symlink() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let (mut data, legacy): (Self, bool) = match fs::read(&path) {
            Ok(bytes) => {
                let doc: Value = serde_json::from_slice(&bytes)?;
                let legacy = doc.get("default").is_some();
                (serde_json::from_value(doc)?, legacy)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => (Self::default(), false),
            Err(e) => return Err(e),
        };
        if !data.hosts.iter().all(|h| valid(h))
            || data
                .default
                .as_ref()
                .is_some_and(|h| !data.hosts.contains(h))
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        data.sync_runtime(dir, false)?;
        if legacy {
            atomic(&path, &serde_json::to_string(&data)?, false).map_err(io::Error::other)?;
        }
        Ok(data)
    }
    fn sync_runtime(&mut self, dir: &Path, publish: bool) -> io::Result<()> {
        let root = crate::sessions::history::host_dir()
            .ok_or_else(|| io::Error::other("missing absolute settings directory"))?;
        // Standalone catalogs without a configured host must not modify the user profile.
        let configured = std::env::var_os("VIBE_SETTINGS").is_some_and(|p| !p.is_empty())
            || dir == root.join("agents/state")
            || std::env::var_os("VIBE_AGENTS_STATE_DIR").as_deref() == Some(dir.as_os_str());
        let settings_path = if configured { &root } else { dir }.join("settings.toml");
        crate::remote::hosts::sync_selection(
            &settings_path,
            &self.hosts,
            &mut self.default,
            publish,
            !publish,
        )
    }
}
pub struct Hosts {
    dir: PathBuf,
    saved: Saved,
    pub catalog: Catalog,
    pending: Option<(Attempt, Key)>,
}
impl Hosts {
    pub fn open(dir: &Path) -> io::Result<Self> {
        if !dir.is_absolute() || dir.is_symlink() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let saved = Saved::load(dir)?;
        Ok(Self {
            dir: dir.into(),
            saved,
            catalog: Catalog::default(),
            pending: None,
        })
    }
    pub fn reload(&mut self) -> Checked<()> {
        let next = Saved::load(&self.dir).map_err(|_| "storage")?;
        if self.saved.hosts.difference(&next.hosts).next().is_some() {
            self.catalog = Catalog::default();
            self.pending = None;
        }
        self.saved = next;
        Ok(())
    }
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.saved.hosts.iter().map(String::as_str)
    }
    pub fn default_host(&self) -> &str {
        self.saved.default.as_deref().unwrap_or("here")
    }
    pub fn edit(&mut self, operation: &str, host: &str) -> Checked<()> {
        self.change(operation, host, None)
    }
    fn change(&mut self, operation: &str, host: &str, old: Option<&str>) -> Checked<()> {
        let normalized;
        let host = if matches!(operation, "add" | "rename") {
            normalized = Self::normalize(host)?;
            normalized.as_str()
        } else {
            host
        };
        if !(valid(host) || operation == "default_set" && host == "here") {
            return Err("invalid_host");
        }
        let save = || -> io::Result<Checked<Saved>> {
            let _guard = Saved::lock(&self.dir)?;
            let mut next = Saved::load_locked(&self.dir)?;
            let previous = next.default.clone();
            match operation {
                "add" | "rename" => {
                    if let Some(old) = old {
                        if !next.hosts.remove(old) {
                            return Ok(Err("unknown_host"));
                        }
                        if next.default.as_deref() == Some(old) {
                            next.default = Some(host.into());
                        }
                    }
                    if next
                        .hosts
                        .iter()
                        .any(|name| name.eq_ignore_ascii_case(host))
                        || !next.hosts.insert(host.into())
                    {
                        return Ok(Err("duplicate_host"));
                    }
                }
                "remove" => {
                    if !next.hosts.remove(host) {
                        return Ok(Err("unknown_host"));
                    }
                    if next.default.as_deref() == Some(host) {
                        next.default = None;
                    }
                }
                "default_set" if host == "here" => next.default = None,
                "default_set" if next.hosts.contains(host) => next.default = Some(host.into()),
                _ => return Ok(Err("unknown_host")),
            }
            if operation == "default_set" || next.default != previous {
                next.sync_runtime(&self.dir, true)?;
            }
            atomic(
                &self.dir.join("hosts.json"),
                &serde_json::to_string(&next)?,
                false,
            )?;
            Ok(Ok(next))
        };
        self.saved = save().map_err(|_| "storage")??;
        if operation == "remove" || old.is_some() {
            self.reset_health(old.unwrap_or(host));
            self.cancel();
        }
        Ok(())
    }
    fn reset_health(&mut self, host: &str) {
        if self.catalog.disconnect(host).is_err() {
            // Forgetting a changed key requires a new provider generation before re-probing.
            self.catalog = Catalog::default();
        }
    }
    pub fn begin(&mut self, host: &str) -> Checked<Attempt> {
        self.reload()?;
        if !self.saved.hosts.contains(host) {
            return Err("unknown_host");
        }
        self.cancel();
        self.catalog.begin(host).map_err(|_| "blocked")
    }
    pub fn scan(host: &str) -> Checked<Key> {
        let target = Endpoint::parse(host)?;
        let output = target.probe().output().map_err(|_| "probe_failed")?;
        if !output.status.success() {
            return Err("disconnected");
        }
        let data = std::str::from_utf8(&output.stdout).map_err(|_| "invalid_key")?;
        let mut keys = data.lines().filter(|l| !l.starts_with('#')).map(|l| {
            let mut fields = l.split_ascii_whitespace();
            if fields.next() != Some(target.lookup.as_str()) || fields.next() != Some("ssh-ed25519")
            {
                return Err("invalid_key");
            }
            Key::parse("ssh-ed25519", fields.next().ok_or("invalid_key")?)
                .map_err(|_| "invalid_key")
        });
        let key = keys.next().ok_or("disconnected")??;
        if keys.any(|v| v.as_ref() != Ok(&key)) {
            return Err("ambiguous_key");
        }
        Ok(key)
    }
    pub fn finish(&mut self, a: Attempt, key: Checked<Key>) -> Checked<Option<String>> {
        self.catalog.check(&a).map_err(|_| "superseded")?;
        let result = key.and_then(|k| {
            let lookup = Endpoint::parse(a.host())?.lookup;
            let external = external(&lookup)?;
            let path = self.dir.join("known_hosts");
            if path.is_symlink() {
                return Err("storage");
            }
            let own = match fs::read_to_string(path) {
                Ok(t) => t,
                Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
                Err(_) => return Err("storage"),
            };
            match ssh_keys::inspect(&lookup, &k, &format!("{external}\n{own}"), false) {
                Ok(Trust::Trusted) => Ok(None),
                Ok(Trust::Confirm) => Ok(Some(k)),
                _ => Err("key_refused"),
            }
        });
        match result {
            Ok(Some(k)) => {
                let fp = k.fingerprint();
                self.pending = Some((a, k));
                Ok(Some(fp))
            }
            Ok(None) => {
                self.mark_available(&a)?;
                Ok(None)
            }
            Err(e) => {
                if e == "key_refused" {
                    let _ = self.catalog.finish(&a, "", "", true);
                } else {
                    let _ = self.catalog.lost(&a, minute());
                }
                Err(e)
            }
        }
    }
    fn mark_available(&mut self, a: &Attempt) -> Checked<()> {
        // This probe reports SSH transport reachability only, not a remote runtime build.
        self.catalog
            .finish(a, "ssh-ed25519", "ssh-ed25519", false)
            .map_err(|_| "superseded")
    }
    pub fn cancel(&mut self) {
        if let Some((a, _)) = self.pending.take() {
            let _ = self.catalog.disconnect(a.host());
        }
    }
    pub fn trust(&mut self, host: &str, fp: &str) -> Checked<()> {
        self.reload()?;
        let (a, key) = self.pending.as_ref().ok_or("no_pending_key")?;
        if !self.saved.hosts.contains(host) || a.host() != host || key.fingerprint() != fp {
            return Err("superseded");
        }
        KeyStore::new(self.dir.clone())
            .map_err(|_| "storage")?
            .accept(
                &self.catalog,
                a,
                Person,
                key,
                &external(&Endpoint::parse(host)?.lookup)?,
                false,
            )
            .map_err(|_| "key_refused")?;
        let (a, _) = self.pending.take().unwrap();
        self.mark_available(&a)
    }
    pub fn forget(&mut self, host: &str) -> Checked<()> {
        self.reload()?;
        if !self.saved.hosts.contains(host) {
            return Err("unknown_host");
        }
        KeyStore::new(self.dir.clone())
            .map_err(|_| "storage")?
            .forget(Person, &Endpoint::parse(host)?.lookup)
            .map_err(|_| "storage")?;
        self.cancel();
        self.reset_health(host);
        Ok(())
    }
    pub(crate) fn call(&mut self, m: &str, p: &Value) -> Checked<Value> {
        self.reload()?;
        let h = p["host"].as_str().unwrap_or("");
        let ru = p["en"] == false;
        match m {
            "remote.hosts.list" => {
                let hosts: Vec<_> = self
                    .names()
                    .map(|name| {
                        json!({
                            "host": name,
                            "health": self.catalog.health(name).word(ru),
                            "unreachable": self.catalog.unreachable(name, ru).map(|t| t.0)
                        })
                    })
                    .collect();
                return Ok(json!({"default":self.default_host(),"hosts":hosts}));
            }
            "remote.hosts.add" | "remote.hosts.remove" | "remote.hosts.default_set" => {
                self.edit(m.trim_start_matches("remote.hosts."), h)?
            }
            "remote.hosts.test" => {
                let a = self.begin(h)?;
                let fp = self.finish(a, Self::scan(h))?;
                return Ok(json!({"fingerprint":fp,"health":self.catalog.health(h).word(ru)}));
            }
            "remote.ssh.trust" => {
                self.trust(h, p["fingerprint"].as_str().ok_or("missing_fingerprint")?)?
            }
            "remote.ssh.forget" => self.forget(h)?,
            "remote.ssh.plan" if self.saved.hosts.contains(h) => {
                let parsed = Endpoint::parse(h)?;
                let target = ssh::Target {
                    destination: parsed.destination,
                    port: (parsed.port != 22).then_some(parsed.port),
                    identity_file: None,
                    jump: None,
                    unclaimed_hostname: None,
                };
                let client = ssh::Client {
                    platform: if cfg!(windows) {
                        ssh::Platform::Windows
                    } else if cfg!(target_os = "macos") {
                        ssh::Platform::Mac
                    } else {
                        ssh::Platform::Linux
                    },
                    state: self.dir.clone(),
                    targets: [(h.into(), target)].into(),
                    reuse: None,
                };
                let mode = match p["mode"].as_str() {
                    Some("sftp") => ssh::Mode::Sftp,
                    Some("forwards") => ssh::Mode::SavedForwards,
                    _ => ssh::Mode::Managed,
                };
                let plan = client
                    .plan(h, Person, mode, String::new())
                    .map_err(|_| "invalid_host")?;
                return Ok(json!({"program":plan.program,"args":plan.args}));
            }
            _ => return Err("unknown_host"),
        }
        Ok(json!({"ok":true}))
    }
}
fn minute() -> u16 {
    (std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        / 60
        % 1440) as u16
}
fn external(host: &str) -> Checked<String> {
    let home = std::env::home_dir().ok_or("storage")?.join(".ssh");
    let mut records = String::new();
    for path in [
        home.join("known_hosts"),
        home.join("known_hosts2"),
        PathBuf::from("/etc/ssh/ssh_known_hosts"),
        PathBuf::from("/etc/ssh/ssh_known_hosts2"),
    ] {
        if path.try_exists().map_err(|_| "storage")? {
            // The terminal executor is PTY-only. Use the read-only OpenSSH lookup
            // so hashed entries are matched without exposing unrelated records.
            let out = Command::new("ssh-keygen")
                .args(["-F", host, "-f"])
                .arg(path)
                .output()
                .map_err(|_| "storage")?;
            if !out.stderr.is_empty()
                || !(out.status.success() || out.status.code() == Some(1) && out.stdout.is_empty())
            {
                return Err("key_refused");
            }
            let data = std::str::from_utf8(&out.stdout).map_err(|_| "storage")?;
            for line in data.lines().filter(|l| !l.starts_with('#')) {
                let mut fields = line.split_whitespace();
                let first = fields.next().ok_or("key_refused")?;
                if first.starts_with('@') {
                    records.push_str(first);
                    records.push(' ');
                    fields.next().ok_or("key_refused")?;
                }
                records.push_str(host);
                records.push(' ');
                records.push_str(&fields.collect::<Vec<_>>().join(" "));
                records.push('\n');
            }
        }
    }
    Ok(records)
}

#[test]
fn hosts_json_health_tracks_confirmed_state() {
    let tmp = tempfile::tempdir().unwrap();
    let mut store = Hosts::open(tmp.path()).unwrap();
    store.edit("add", "build").unwrap();
    let check = |s: &mut Hosts, en: &str, ru: &str| {
        for (english, word) in [(true, en), (false, ru)] {
            let result = s.call("remote.hosts.list", &json!({"en":english})).unwrap();
            assert_eq!(result["hosts"][0]["health"], word);
        }
    };
    check(&mut store, "disconnected", "отключён");
    let a = store.begin("build").unwrap();
    check(&mut store, "connecting", "подключается");
    store.mark_available(&a).unwrap();
    check(&mut store, "available", "доступен");
    let a = store.begin("build").unwrap();
    assert!(store.catalog.finish(&a, "", "", true).is_err());
    check(&mut store, "blocked", "заблокирован");
}

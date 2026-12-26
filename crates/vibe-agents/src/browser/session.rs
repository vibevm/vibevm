#![deny(unsafe_code)]
//! Local pane state. The file lock serializes short CLI and viewer transactions.
use super::{
    Tabs,
    gate::{Agent, Gate},
};
use crate::desktop_auto::Policy;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    path::Path,
};

#[derive(Clone, Default, PartialEq)]
pub struct Settings {
    pub agents_enabled: bool,
    pub computer_enabled: bool,
    pub hidden_apps: BTreeMap<String, bool>,
}
impl Settings {
    pub fn apply_preferences(&mut self, prefs: &Value) {
        if let Some(on) = prefs["browser"]["agent_browser_use"].as_bool() {
            self.agents_enabled = on;
        }
    }
    pub fn desktop(&self) -> Result<Policy, crate::desktop_auto::Error> {
        let mut policy = Policy::default();
        policy.interactive_enable(self.computer_enabled);
        for (app, hide) in &self.hidden_apps {
            policy.configure_hidden(app, *hide, true)?;
        }
        Ok(policy)
    }
}
#[derive(Default, Serialize, Deserialize)]
pub struct Session {
    pub tabs: Tabs,
    pub gate: Gate,
    pub pending: Option<(Agent, super::gate::Class, String)>,
    pub controlling: Option<Agent>,
    pub pages: BTreeMap<u64, Page>,
}
#[derive(Default, Serialize, Deserialize)]
pub struct Page {
    pub nodes: Vec<Value>,
    pub console: Capture,
    pub network: Capture,
}

/// The only insertion path cleans before retaining an event. Deserialization
/// goes through the same path even for a restored or imported session.
#[derive(Default, Serialize, Deserialize)]
#[serde(from = "Vec<Value>")]
pub struct Capture(Vec<Value>);
impl Capture {
    pub fn push(&mut self, mut row: Value) {
        super::gate::redact(&mut row);
        self.0.push(row);
    }
}
impl std::ops::Deref for Capture {
    type Target = [Value];
    fn deref(&self) -> &[Value] {
        &self.0
    }
}
impl From<Vec<Value>> for Capture {
    fn from(rows: Vec<Value>) -> Self {
        let mut capture = Self::default();
        for row in rows {
            capture.push(row);
        }
        capture
    }
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Browser {
    agents_enabled: Option<bool>,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Computer {
    agents_enabled: bool,
    hidden_apps: BTreeMap<String, bool>,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Agents {
    browser: Browser,
    computer: Computer,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Config {
    agents: Agents,
}

fn settings(dir: &Path) -> io::Result<(Settings, Option<bool>)> {
    settings_with(dir, &super::preferences())
}
fn settings_with(dir: &Path, prefs: &Value) -> io::Result<(Settings, Option<bool>)> {
    let config: Config = match fs::read_to_string(dir.join("browser.toml")) {
        Ok(text) => toml::from_str(&text).map_err(io::Error::other)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => Config::default(),
        Err(e) => return Err(e),
    };
    let mut policy = Settings {
        agents_enabled: config.agents.browser.agents_enabled.unwrap_or(false),
        computer_enabled: config.agents.computer.agents_enabled,
        hidden_apps: config.agents.computer.hidden_apps,
    };
    policy.apply_preferences(prefs);
    // Either explicit opt-out vetoes automation. Never turn a host grant
    // into a durable local grant when only desktop settings changed.
    let local = config.agents.browser.agents_enabled;
    if local == Some(false) {
        policy.agents_enabled = false;
    }
    Ok((policy, local))
}
fn sessions(dir: &Path) -> io::Result<BTreeMap<String, Session>> {
    match fs::read(dir.join("browser.sessions")) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Default::default()),
        Err(e) => Err(e),
    }
}
pub fn read(dir: &Path, tree: &str) -> io::Result<Session> {
    let _lock = open_scrubbed(dir)?;
    let mut session = sessions(dir)?.remove(tree).unwrap_or_default();
    session.gate.enable(settings(dir)?.0.agents_enabled);
    for page in session.pages.values_mut() {
        for row in &mut page.nodes {
            super::gate::redact(row);
        }
    }
    Ok(session)
}
fn store(dir: &Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    tmp.persist(dir.join(name))?;
    Ok(())
}
// Serialize the migration with writers. Do not treat worktree paths as
// header names: a path containing e.g. ‘key’ is still a valid map key.
fn scrub_existing_once(dir: &Path) -> io::Result<()> {
    const MARKER: &str = "browser.redacted.v1";
    if dir.join(MARKER).try_exists()? {
        return Ok(());
    }
    let mut total = 0;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let sessions = name == "browser.sessions";
        if !(sessions || name.starts_with("browser") && name.ends_with(".json")) {
            continue;
        }
        if !entry.file_type()?.is_file() {
            return Err(io::Error::other("invalid browser state file"));
        }
        let mut data: Value = serde_json::from_slice(&fs::read(entry.path())?)?;
        let count = if sessions {
            let trees = data
                .as_object_mut()
                .ok_or_else(|| io::Error::other("invalid browser sessions"))?;
            trees.values_mut().map(super::gate::redact_count).sum()
        } else {
            super::gate::redact_count(&mut data)
        };
        if count > 0 {
            store(dir, name, &serde_json::to_vec(&data)?)?;
            total += count;
        }
    }
    store(dir, MARKER, b"1")?;
    if total > 0 {
        eprintln!("browser redacted fields: {total}");
    }
    Ok(())
}
fn open_scrubbed(dir: &Path) -> io::Result<fs::File> {
    fs::create_dir_all(dir)?;
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let lock = options.open(dir.join("browser.lock"))?;
    lock.lock()?;
    scrub_existing_once(dir)?;
    Ok(lock)
}
pub fn transaction<T>(
    dir: &Path,
    tree: &str,
    apply: impl FnOnce(&mut Settings, &mut Session) -> T,
) -> io::Result<T> {
    let _lock = open_scrubbed(dir)?;
    let mut trees = sessions(dir)?;
    let (mut policy, local) = settings(dir)?;
    let original = policy.clone();
    let session = trees.entry(tree.into()).or_default();
    session.gate.enable(policy.agents_enabled);
    let result = apply(&mut policy, session);
    for session in trees.values_mut() {
        session.gate.enable(policy.agents_enabled);
        if !policy.agents_enabled {
            session.controlling = None;
            session.pending = None;
        }
        for page in session.pages.values_mut() {
            let tree = super::snapshot::mask(
                serde_json::json!({"nodes":page.nodes}),
                "",
                || Ok(()),
                |_, _| Err(super::Error::Retry),
            );
            page.nodes = tree
                .ok()
                .and_then(|v| v["nodes"].as_array().cloned())
                .unwrap_or_default();
            for row in page
                .console
                .0
                .iter_mut()
                .chain(&mut page.network.0)
                .chain(&mut page.nodes)
            {
                super::gate::redact(row);
            }
        }
    }
    store(dir, "browser.sessions", &serde_json::to_vec(&trees)?)?;
    if original != policy {
        let config = Config {
            agents: Agents {
                browser: Browser {
                    agents_enabled: if original.agents_enabled == policy.agents_enabled {
                        local
                    } else {
                        Some(policy.agents_enabled)
                    },
                },
                computer: Computer {
                    agents_enabled: policy.computer_enabled,
                    hidden_apps: policy.hidden_apps,
                },
            },
        };
        store(
            dir,
            "browser.toml",
            toml::to_string(&config)
                .map_err(io::Error::other)?
                .as_bytes(),
        )?;
    }
    Ok(result)
}

#[test]
fn local_veto_and_host_veto_both_win() {
    let dir = tempfile::tempdir().unwrap();
    for (local, host) in [(true, false), (false, true), (true, true)] {
        fs::write(
            dir.path().join("browser.toml"),
            format!("agents.browser.agents_enabled={local}"),
        )
        .unwrap();
        let prefs = serde_json::json!({"browser":{"agent_browser_use":host}});
        assert_eq!(
            settings_with(dir.path(), &prefs).unwrap().0.agents_enabled,
            local && host
        );
    }
}

#[test]
fn first_read_scrubs_without_replacing_clean_files() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let tree = "worktree-with-session-key";
    let mut session = Session::default();
    session.pages.insert(1, Page::default());
    let mut data = serde_json::json!({(tree):session});
    data[tree]["pages"]["1"]["network"] = serde_json::json!([{"headers":{"Cookie":"private"}}]);
    let file = dir.join("browser.sessions");
    fs::write(&file, data.to_string()).unwrap();
    let clean = dir.join("browser-clean.json");
    fs::write(&clean, "[  ]").unwrap();
    assert_eq!(
        read(dir, tree).unwrap().pages[&1].network[0]["headers"]["Cookie"],
        "[redacted]"
    );
    assert!(!fs::read_to_string(&file).unwrap().contains("private"));
    assert_eq!(fs::read_to_string(clean).unwrap(), "[  ]");
    let old = fs::metadata(&file).unwrap().modified().unwrap();
    read(dir, tree).unwrap();
    assert_eq!(fs::metadata(file).unwrap().modified().unwrap(), old);
}

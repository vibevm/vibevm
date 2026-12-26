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
    pub console: Vec<Value>,
    pub network: Vec<Value>,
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
    let mut session = sessions(dir)?.remove(tree).unwrap_or_default();
    session.gate.enable(settings(dir)?.0.agents_enabled);
    for page in session.pages.values_mut() {
        for row in &mut page.network {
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
pub fn transaction<T>(
    dir: &Path,
    tree: &str,
    apply: impl FnOnce(&mut Settings, &mut Session) -> T,
) -> io::Result<T> {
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
            for row in &mut page.console {
                super::gate::redact(row);
            }
        }
    }
    // Store private runtime data separately; only the admitted Secrets path
    // may return original network headers. Never persist the gate switch here.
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

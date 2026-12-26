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

#[derive(Default, Serialize, Deserialize)]
pub struct Settings {
    pub agents_enabled: bool,
    pub computer_enabled: bool,
    pub hidden_apps: BTreeMap<String, bool>,
}
impl Settings {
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
struct Local {
    settings: Settings,
    trees: BTreeMap<String, Session>,
}

pub fn read(dir: &Path, tree: &str) -> io::Result<Session> {
    let mut local: Local = match fs::read(dir.join("browser.json")) {
        Ok(bytes) => serde_json::from_slice(&bytes)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => Local::default(),
        Err(e) => return Err(e),
    };
    Ok(local.trees.remove(tree).unwrap_or_default())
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
    let path = dir.join("browser.json");
    let mut local: Local = match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => Local::default(),
        Err(e) => return Err(e),
    };
    let session = local.trees.entry(tree.into()).or_default();
    session.gate.enable(local.settings.agents_enabled);
    let result = apply(&mut local.settings, session);
    for session in local.trees.values_mut() {
        session.gate.enable(local.settings.agents_enabled);
        if !local.settings.agents_enabled {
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
            for row in page.network.iter_mut().chain(&mut page.console) {
                super::gate::redact(row);
            }
        }
    }
    let tmp = dir.join(format!("browser.{}.tmp", std::process::id()));
    let mut out = options.create_new(true).open(&tmp)?;
    let write = || -> io::Result<()> {
        out.write_all(&serde_json::to_vec(&local)?)?;
        out.sync_all()?;
        drop(out);
        fs::rename(&tmp, path)
    };
    if let Err(e) = write() {
        let _ = fs::remove_file(tmp);
        return Err(e);
    }
    Ok(result)
}

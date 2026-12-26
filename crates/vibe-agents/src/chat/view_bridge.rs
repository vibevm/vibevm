#![deny(unsafe_code)]
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
};
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Terminal,
    Chat,
    Structured,
}
impl Mode {
    pub fn alternate(self, ru: bool, readable: bool) -> Option<&'static str> {
        match (self, ru) {
            (Self::Structured, true) => Some("Продолжить в терминале"),
            (Self::Structured, false) => Some("Continue in terminal"),
            _ if !readable => None,
            (Self::Chat, true) => Some("Терминал"),
            (Self::Chat, false) => Some("Terminal"),
            (Self::Terminal, true) => Some("Беседа"),
            _ => Some("Chat"),
        }
    }
    /// The handoff callback owns the process fence and may refuse a busy turn.
    pub fn toggle(&mut self, readable: bool, handoff: impl FnOnce() -> bool) -> bool {
        *self = match *self {
            Self::Structured if handoff() => Self::Terminal,
            Self::Chat if readable => Self::Terminal,
            Self::Terminal if readable => Self::Chat,
            _ => return false,
        };
        true
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pane {
    pub session: String,
    pub chord: Option<String>,
    pub config: Option<PathBuf>,
    pub revision: u64,
    pub subagent: Option<String>,
}
#[derive(Debug, PartialEq)]
pub enum Refusal {
    Unbound,
    Dead,
    Full,
    Stale,
}
#[derive(Default)]
pub struct Registry(BTreeMap<String, Pane>);
impl Registry {
    pub fn register(
        &mut self,
        id: String,
        pane: Pane,
        live: impl Fn(&str, &str) -> bool,
    ) -> Result<(), Refusal> {
        if !live(&id, &pane.session) {
            return Err(Refusal::Dead);
        }
        if pane.chord.as_ref().is_none_or(|s| s.trim().is_empty())
            && !pane
                .config
                .as_ref()
                .is_some_and(|p| p.is_absolute() && p.read_dir().is_ok())
        {
            return Err(Refusal::Unbound);
        }
        if let Some(old) = self.0.get(&id) {
            if old.session == pane.session && pane.revision <= old.revision {
                return Err(Refusal::Stale);
            }
        } else if self.0.len() >= 1024 {
            return Err(Refusal::Full);
        }
        self.0.insert(id, pane);
        Ok(())
    }
    pub fn observe(
        &mut self,
        id: &str,
        session: &str,
        revision: u64,
        subagent: Option<String>,
    ) -> Result<(), Refusal> {
        let p = self
            .0
            .get_mut(id)
            .filter(|p| p.session == session)
            .ok_or(Refusal::Dead)?;
        if revision <= p.revision {
            return Err(Refusal::Stale);
        }
        p.revision = revision;
        p.subagent = subagent;
        Ok(())
    }
    pub fn get(&self, id: &str) -> Option<&Pane> {
        self.0.get(id)
    }
    pub fn navigate(&self, id: &str, send: impl FnOnce(&str, &str)) -> Result<(), Refusal> {
        let pane = self.get(id).ok_or(Refusal::Dead)?;
        send(id, pane.chord.as_deref().ok_or(Refusal::Unbound)?);
        Ok(())
    }
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let mut tmp =
            tempfile::NamedTempFile::new_in(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
        serde_json::to_writer(&mut tmp, &self.0)?;
        tmp.as_file().sync_all()?;
        tmp.persist(path)?;
        Ok(())
    }
    pub fn restore(path: &Path, live: impl Fn(&str, &str) -> bool) -> io::Result<Self> {
        super::preferences::Chat::load().restore(path, live)
    }
    pub(super) fn restore_live(path: &Path, live: impl Fn(&str, &str) -> bool) -> io::Result<Self> {
        let entries: BTreeMap<String, Pane> = serde_json::from_reader(std::fs::File::open(path)?)?;
        if entries.len() > 2048 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut s = Self::default();
        for (id, pane) in entries {
            let _ = s.register(id, pane, &live);
        }
        s.save(path)?;
        Ok(s)
    }
}
/// Only state-relative assets; no user settings target is part of this plan.
pub struct Launch {
    pub plugin: PathBuf,
    pub overlay: PathBuf,
    pub wait_ms: u64,
}
pub fn plan(state: &Path, cli_present: bool, status: bool, navigation: bool) -> Option<Launch> {
    (cli_present && status && navigation).then(|| Launch {
        plugin: state.join("agent-view"),
        overlay: state.join("status-hooks.json"),
        wait_ms: 200,
    })
}
impl Launch {
    pub fn attach(&self, cmd: &mut std::process::Command) {
        cmd.arg("--plugin-dir")
            .arg(&self.plugin)
            .arg("--settings")
            .arg(&self.overlay);
    }
}

pub fn configured(
    path: &Path,
    state: &Path,
    cli_present: bool,
    plugins_allowed: bool,
) -> Option<Launch> {
    let a = crate::sessions::history::agents_at(path).unwrap_or_default();
    let enabled = |k: &str| a.get(k).and_then(toml::Value::as_bool).unwrap_or(true);
    let launch = plan(
        state,
        cli_present,
        enabled("status_hooks"),
        plugins_allowed && enabled("claude_subagent_navigation"),
    )?;
    if state.is_symlink() || launch.plugin.is_symlink() {
        return None;
    }
    std::fs::create_dir_all(&launch.plugin).ok()?;
    Some(launch)
}

#[test]
fn configured_creates_only_permitted_plugin() {
    let tmp = tempfile::tempdir().unwrap();
    let host = tmp.path().join("settings.toml");
    let state = tmp.path().join("state");
    assert!(configured(&host, &state, true, false).is_none());
    assert!(!state.exists());
    assert!(
        configured(&host, &state, true, true)
            .unwrap()
            .plugin
            .is_dir()
    );
}

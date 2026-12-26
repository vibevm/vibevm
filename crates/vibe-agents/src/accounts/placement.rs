#![deny(unsafe_code)]
use super::rotation::TerminalPolicy;
use crate::{remote::wsl_vm, sessions::history::agents_at};
use std::{
    io,
    path::{Path, PathBuf},
};
use toml::{Table, Value};

/// Host preferences plus an allowlisted personal checkout overlay.
pub struct Placement(Table);
impl Placement {
    pub fn read(path: &Path) -> Self {
        Self(agents_at(path).unwrap_or_default())
    }
    pub fn for_workspace(cwd: &Path) -> Self {
        let mut prefs = crate::sessions::history::host_dir()
            .map(|dir| Self::read(&dir.join("settings.toml")))
            .unwrap_or_else(|| Self(Table::new()));
        for root in cwd.ancestors() {
            for name in [".vibe", ".vibevm"] {
                let dir = root.join(name);
                match dir.symlink_metadata() {
                    Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                    Ok(m) if m.is_dir() => (),
                    _ => return prefs,
                }
                let file = dir.join("settings.local.toml");
                if file.symlink_metadata().is_ok_and(|m| m.is_file())
                    && let Some(local) = agents_at(&file)
                {
                    prefs.overlay(local);
                }
                return prefs;
            }
            if root.join(".git").exists() {
                break;
            }
        }
        prefs
    }
    fn overlay(&mut self, local: Table) {
        for key in ["windows_runtime_default", "codex_session_source_home"] {
            if let Some(value) = local.get(key).filter(|v| v.is_table()) {
                self.0.insert(key.into(), value.clone());
            }
        }
        if let Some(accounts) = local.get("accounts").and_then(Value::as_table)
            && let Some(target) = self
                .0
                .entry("accounts")
                .or_insert_with(|| Value::Table(Table::new()))
                .as_table_mut()
        {
            for key in [
                "windows_location",
                "windows_wsl_distro",
                "antigravity_switch_running_sessions",
                "claude_switch_running_sessions",
            ] {
                if let Some(value) = accounts.get(key).filter(|v| v.is_str()) {
                    target.insert(key.into(), value.clone());
                }
            }
        }
    }
    pub(crate) fn current() -> Self {
        Self::for_workspace(&std::env::current_dir().unwrap_or_default())
    }
    fn account(&self, key: &str) -> Option<&str> {
        self.0.get("accounts")?.get(key)?.as_str()
    }
    pub fn switch(&self, provider: &str) -> TerminalPolicy {
        self.configured_switch(provider).unwrap_or_default()
    }
    pub(crate) fn configured_switch(&self, provider: &str) -> Option<TerminalPolicy> {
        let key = match provider {
            "claude" => "claude_switch_running_sessions",
            "antigravity" | "agy" => "antigravity_switch_running_sessions",
            _ => return None,
        };
        Some(match self.account(key)? {
            "restart" => TerminalPolicy::Restart,
            "keep" => TerminalPolicy::Keep,
            _ => TerminalPolicy::Ask,
        })
    }
    /// Resolve against discovery, not an arbitrary UNC hostname. First entry is the default distro.
    pub fn windows<'a>(
        &self,
        accounts: bool,
        installed: &'a [String],
    ) -> io::Result<Option<&'a str>> {
        let runtime = self.0.get("windows_runtime_default");
        let wsl = runtime.and_then(|v| v.get("kind")).and_then(Value::as_str) == Some("wsl");
        let location = if accounts {
            self.account("windows_location")
        } else {
            None
        };
        if location == Some("host") || (!wsl && location != Some("wsl")) {
            return Ok(None);
        }
        let pin = accounts
            .then(|| self.account("windows_wsl_distro"))
            .flatten()
            .or_else(|| runtime?.get("distro")?.as_str());
        let name = installed
            .iter()
            .find(|s| pin.is_none_or(|p| s.eq_ignore_ascii_case(p)))
            .ok_or(io::ErrorKind::NotFound)?;
        wsl_vm::unc(name, "/").map_err(|_| io::ErrorKind::InvalidInput)?;
        Ok(Some(name))
    }
    pub fn account_home(
        &self,
        installed: &[String],
        host: &Path,
        linux: &str,
    ) -> io::Result<PathBuf> {
        match self.windows(true, installed)? {
            None => Ok(host.to_owned()),
            Some(name) => wsl_vm::unc(name, linux)
                .map(PathBuf::from)
                .map_err(|_| io::ErrorKind::InvalidInput.into()),
        }
    }
    pub fn host_source(&self, fallback: &Path) -> io::Result<PathBuf> {
        let host = self
            .0
            .get("codex_session_source_home")
            .and_then(|v| v.get("host"))
            .map(|v| v.as_str().map(Path::new).ok_or(io::ErrorKind::InvalidInput))
            .transpose()?
            .unwrap_or(fallback);
        if !host.is_absolute()
            || host
                .components()
                .any(|c| c == std::path::Component::ParentDir)
            || host.ancestors().any(Path::is_symlink)
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(host.to_owned())
    }
    pub fn session_source(&self, installed: &[String], host: &Path) -> io::Result<PathBuf> {
        let source = self.0.get("codex_session_source_home");
        let linux = match self.windows(true, installed)? {
            None => return self.host_source(host),
            Some(name) => source
                .and_then(|v| {
                    v.get("wsl")?
                        .as_table()?
                        .iter()
                        .find(|(k, _)| k.eq_ignore_ascii_case(name))?
                        .1
                        .as_str()
                })
                .ok_or(io::ErrorKind::NotFound)?,
        };
        self.account_home(installed, host, linux)
    }
    pub(crate) fn launch_history(managed: &str) -> Result<(), &'static str> {
        Self::current().seed_history(managed)
    }
    pub(crate) fn seed_history(&self, managed: &str) -> Result<(), &'static str> {
        let placement = self;
        let managed = Path::new(managed);
        if placement
            .0
            .get("codex_share_history")
            .and_then(Value::as_bool)
            == Some(false)
            || managed.join("sessions").symlink_metadata().is_ok()
        {
            return Ok(());
        }
        let home = std::env::home_dir().ok_or("invalid_home")?.join(".codex");
        #[cfg(windows)]
        let source = {
            let installed = if placement.windows(true, &[]).is_err() {
                distributions()?
            } else {
                vec![]
            };
            placement
                .session_source(&installed, &home)
                .map_err(|_| "invalid_home")?
        };
        #[cfg(not(windows))]
        let source = placement.host_source(&home).map_err(|_| "invalid_home")?;
        if source.is_symlink() {
            return Err("invalid_home");
        }
        let shared = source.join("sessions");
        if shared.try_exists().map_err(|_| "invalid_home")? {
            placement
                .codex_history(managed, &shared)
                .map_err(|_| "invalid_history")?;
        }
        Ok(())
    }
    /// Only link a new account's sessions directory. Never replace an existing link or history.
    pub fn codex_history(&self, managed: &Path, shared: &Path) -> io::Result<PathBuf> {
        let sessions = managed.join("sessions");
        if self.0.get("codex_share_history").and_then(Value::as_bool) == Some(false)
            || sessions.try_exists()?
            || sessions.is_symlink()
        {
            return Ok(sessions);
        }
        if !managed.is_absolute()
            || !shared.is_absolute()
            || managed.is_symlink()
            || shared.is_symlink()
            || !shared.is_dir()
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(shared, &sessions)?;
        #[cfg(windows)]
        std::os::windows::fs::symlink_dir(shared, &sessions)?;
        Ok(sessions)
    }
}

#[cfg(not(windows))]
pub(crate) fn distributions() -> Result<Vec<String>, &'static str> {
    Ok(vec![])
}
#[cfg(windows)]
pub(crate) fn distributions() -> Result<Vec<String>, &'static str> {
    let sys = PathBuf::from(std::env::var_os("SYSTEMROOT").ok_or("system_root")?).join("System32");
    let installed = std::process::Command::new(sys.join("reg.exe"))
        .args([
            "query",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Lxss",
        ])
        .output()
        .map_err(|_| "registry")?
        .status
        .success();
    if !installed {
        return Ok(vec![]);
    }
    let plan = wsl_vm::Discovery::default()
        .probe(true, Some(installed), false, sys)
        .map_err(|_| "unavailable")?;
    let out = std::process::Command::new(plan.program)
        .args(plan.args)
        .output()
        .map_err(|_| "unavailable")?;
    if !out.status.success() {
        return Err("unavailable");
    }
    wsl_vm::distributions(&out.stdout, None).map_err(|_| "invalid_distribution")
}

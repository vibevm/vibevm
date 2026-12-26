#![deny(unsafe_code)]
use super::rotation::TerminalPolicy;
use crate::{remote::wsl_vm, sessions::history::agents_at};
use std::{
    io,
    path::{Path, PathBuf},
};
use toml::{Table, Value};

/// Snapshot of the local host's settings, never request or project overrides.
pub struct Placement(Table);
impl Placement {
    pub fn read(path: &Path) -> Self {
        Self(agents_at(path).unwrap_or_default())
    }
    fn account(&self, key: &str) -> Option<&str> {
        self.0.get("accounts")?.get(key)?.as_str()
    }
    pub fn switch(&self, provider: &str) -> TerminalPolicy {
        let key = match provider {
            "claude" => "claude_switch_running_sessions",
            "antigravity" | "agy" => "antigravity_switch_running_sessions",
            _ => return TerminalPolicy::Ask,
        };
        match self.account(key) {
            Some("restart") => TerminalPolicy::Restart,
            Some("keep") => TerminalPolicy::Keep,
            _ => TerminalPolicy::Ask,
        }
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

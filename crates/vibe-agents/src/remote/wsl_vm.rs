#![deny(unsafe_code)]
use super::{
    Caller, Refusal,
    hosts::{Attempt, Catalog},
    ssh_keys::{Key, KeyStore},
};
use crate::launch_seam::{EnvPolicy, LaunchSpec, PromptChannel, StdioMode};
#[derive(Default)]
pub struct Discovery {
    absent: bool,
}
impl Discovery {
    /// Startup discovery never wakes a distribution. Confirm its GUID and
    /// running state again with `admit` before attaching.
    pub fn startup(
        &mut self,
        prefs: &serde_json::Value,
        windows: bool,
        installed: Option<bool>,
        system_dir: std::path::PathBuf,
    ) -> Result<Option<LaunchSpec>, Refusal> {
        let wsl = &prefs["wsl"];
        let connect = wsl["host"]["connect_on_launch"]
            .as_bool()
            .or_else(|| wsl["connect_on_launch"].as_bool())
            .or_else(|| wsl["host_connect_on_launch"].as_bool())
            .unwrap_or(true);
        if wsl["hosts_enabled"] == false || !connect {
            return Ok(None);
        }
        self.probe(windows, installed, true, system_dir).map(Some)
    }
    /// Availability is a registry observation, not an invocation of the inbox installer.
    pub fn probe(
        &mut self,
        windows: bool,
        installed: Option<bool>,
        running_only: bool,
        system_dir: std::path::PathBuf,
    ) -> Result<LaunchSpec, Refusal> {
        if !windows || self.absent {
            return Err(Refusal::Offline);
        }
        match installed {
            None => return Err(Refusal::Unverified),
            Some(false) => {
                self.absent = true;
                return Err(Refusal::Offline);
            }
            Some(true) => {}
        }
        let mut args = vec!["--list".into(), "--quiet".into()];
        if running_only {
            args.push("--running".into())
        }
        Ok(LaunchSpec {
            program: system_dir
                .join("wsl.exe")
                .to_str()
                .ok_or(Refusal::Invalid)?
                .into(),
            args,
            cwd: system_dir,
            env: Default::default(),
            policy: EnvPolicy::AllowList(vec!["SYSTEMROOT".into(), "USERPROFILE".into()]),
            host_target: crate::HostId("local".into()),
            stdio: StdioMode::Pipes,
            prompt: PromptChannel::None,
            launch_token: format!(
                "{:x}",
                u128::from_be_bytes(super::random()?[..16].try_into().unwrap())
            ),
        })
    }
}
pub fn distributions(bytes: &[u8], default: Option<&str>) -> Result<Vec<String>, Refusal> {
    let prefs = crate::catalog::settings::global();
    ordered(bytes, default, &prefs)
}
pub fn ordered(
    bytes: &[u8],
    default: Option<&str>,
    prefs: &serde_json::Value,
) -> Result<Vec<String>, Refusal> {
    let default = default.or_else(|| prefs["wsl"]["windows_terminal_distro"].as_str());
    let text = if bytes.contains(&0) || bytes.starts_with(&[255, 254]) {
        if !bytes.len().is_multiple_of(2) {
            return Err(Refusal::Invalid);
        }
        String::from_utf16(
            &bytes
                .chunks_exact(2)
                .map(|p| u16::from_le_bytes([p[0], p[1]]))
                .collect::<Vec<_>>(),
        )
        .map_err(|_| Refusal::Invalid)?
    } else {
        std::str::from_utf8(bytes)
            .map_err(|_| Refusal::Invalid)?
            .into()
    };
    let mut names = vec![];
    for name in text.trim_start_matches('\u{feff}').lines().map(str::trim) {
        if name.is_empty() || name.to_ascii_lowercase().starts_with("docker-desktop") {
            continue;
        }
        validate(name)?;
        names.push(name.to_owned())
    }
    names.sort_by_key(|s| Some(s.as_str()) != default);
    Ok(names)
}
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Running {
    Yes,
    Stopped,
    Unknown,
}
pub fn admit(
    expected_guid: &str,
    registered_guid: &str,
    state: Running,
    explicit_wake: Option<Caller>,
) -> Result<(), Refusal> {
    if expected_guid.is_empty() || expected_guid != registered_guid {
        return Err(Refusal::Superseded);
    }
    match state {
        Running::Yes => Ok(()),
        Running::Unknown => Err(Refusal::Unverified),
        Running::Stopped if explicit_wake == Some(Caller::Person) => Ok(()),
        Running::Stopped => Err(Refusal::Offline),
    }
}
fn validate(s: &str) -> Result<(), Refusal> {
    if s.is_empty()
        || s == "."
        || s.ends_with(['.', ' '])
        || s.contains(['/', ':', '\\', '*', '?', '"', '<', '>', '|'])
        || s.chars().any(char::is_control)
    {
        Err(Refusal::Invalid)
    } else {
        Ok(())
    }
}
pub fn unc(distro: &str, path: &str) -> Result<String, Refusal> {
    validate(distro)?;
    let rest = path.strip_prefix('/').ok_or(Refusal::Invalid)?;
    if !rest.is_empty() {
        for part in rest.split('/') {
            validate(part)?
        }
    }
    Ok(format!(
        r"\\wsl.localhost\{distro}\{}",
        rest.replace('/', r"\")
    ))
}
pub fn linux(distro: &str, path: &str) -> Result<String, Refusal> {
    let rest = path
        .strip_prefix(r"\\wsl.localhost\")
        .ok_or(Refusal::Invalid)?;
    let (owner, suffix) = rest.split_once('\\').ok_or(Refusal::Invalid)?;
    if !distro.eq_ignore_ascii_case(owner) || suffix.contains('/') {
        return Err(Refusal::Denied);
    }
    let path = format!("/{}", suffix.replace('\\', "/"));
    unc(distro, &path)?;
    Ok(path)
}
#[derive(Debug, Default, PartialEq, Eq, Clone, Copy)]
pub enum State {
    #[default]
    Stopped,
    Starting,
    Running,
    Sleeping,
    Error,
}
#[derive(Default)]
pub struct Vm {
    state: State,
    pin: Option<(String, Key)>,
}
impl Vm {
    pub fn state(&self) -> State {
        self.state
    }
    pub fn start(&mut self, caller: Caller) -> Result<(), Refusal> {
        caller.person()?;
        if !matches!(self.state, State::Stopped | State::Sleeping) {
            return Err(Refusal::Occupied);
        }
        self.state = State::Starting;
        Ok(())
    }
    /// The creation result is from the approved provider, never the SSH peer.
    pub fn provision(
        &mut self,
        catalog: &Catalog,
        attempt: &Attempt,
        store: &KeyStore,
        provider_key: Key,
        external: &str,
    ) -> Result<(), Refusal> {
        if self.state != State::Starting {
            return Err(Refusal::Denied);
        }
        if let Some((host, pin)) = &self.pin {
            if host != attempt.host() || pin != &provider_key {
                self.state = State::Error;
                return Err(Refusal::ChangedKey);
            }
        }
        if let Err(e) = store.accept(
            catalog,
            attempt,
            Caller::Person,
            &provider_key,
            external,
            false,
        ) {
            self.state = State::Error;
            return Err(e);
        }
        self.pin = Some((attempt.host().into(), provider_key));
        Ok(())
    }
    pub fn verified(
        &mut self,
        catalog: &Catalog,
        attempt: &Attempt,
        peer: &Key,
    ) -> Result<(), Refusal> {
        if self.state != State::Starting {
            return Err(Refusal::Denied);
        }
        catalog.ready(attempt)?;
        if self
            .pin
            .as_ref()
            .is_none_or(|(host, key)| host != attempt.host() || key != peer)
        {
            self.state = State::Error;
            return Err(Refusal::ChangedKey);
        }
        self.state = State::Running;
        Ok(())
    }
    pub fn suspend(&mut self, caller: Caller) -> Result<(), Refusal> {
        caller.person()?;
        if self.state != State::Running {
            return Err(Refusal::Offline);
        }
        self.state = State::Sleeping;
        Ok(())
    }
    pub fn destroyed(&mut self, caller: Caller) -> Result<(), Refusal> {
        caller.person()?;
        *self = Self::default();
        Ok(())
    }
}

#[test]
fn host_startup_overrides_default() {
    for enabled in [true, false] {
        let prefs = serde_json::json!({"wsl":{"host_connect_on_launch":!enabled,"host":{"connect_on_launch":enabled}}});
        let spec = Discovery::default()
            .startup(&prefs, true, Some(true), Default::default())
            .unwrap();
        assert_eq!(spec.is_some(), enabled);
    }
}

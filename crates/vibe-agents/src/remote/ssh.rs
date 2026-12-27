#![deny(unsafe_code)]
use super::{Caller, Refusal};
mod record;
use crate::{
    HostId,
    launch_seam::{EnvPolicy, LaunchSpec, PromptChannel, StdioMode},
};
pub use record::HostRecord;
use std::{collections::BTreeMap, path::PathBuf};
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Linux,
    Mac,
    Windows,
}
impl Platform {
    pub fn reuse(self, setting: Option<bool>) -> Option<bool> {
        (self != Self::Windows).then_some(setting.unwrap_or(true))
    }
}
pub enum Mode {
    Managed,
    /// Explicit human request for all saved tunnels on this target.
    SavedForwards,
    Sftp,
    Forward {
        local: u16,
        remote: u16,
    },
    Plain {
        rows: u16,
        cols: u16,
    },
}
pub struct Target {
    pub destination: String,
    pub unclaimed_hostname: Option<String>,
    pub port: Option<u16>,
    pub identity_file: Option<String>,
    pub jump: Option<String>,
}
pub struct Client {
    pub platform: Platform,
    pub reuse: Option<bool>,
    pub state: PathBuf,
    pub targets: BTreeMap<String, Target>,
}
fn endpoint(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('-')
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_.:@-[]%".contains(&c))
}
fn identity(
    target: &Target,
    value: &serde_json::Value,
    sftp: bool,
) -> Result<(String, Option<u16>), Refusal> {
    if !(value.is_null() || value.is_object() || value.is_string())
        || ["label", "username"].iter().any(|key| {
            value
                .get(*key)
                .is_some_and(|v| !v.is_null() && !v.is_string())
        })
    {
        return Err(Refusal::Invalid);
    }
    let host = value.get("host").or_else(|| value.get("alias"));
    let raw = match host {
        Some(h) => h.as_str().ok_or(Refusal::Invalid)?,
        None => &target.destination,
    };
    let raw = raw.strip_prefix("ssh://").unwrap_or(raw);
    let (user, host) = match raw.rsplit_once('@') {
        Some((u, h)) => (Some(u), h),
        None => (
            value
                .get("username")
                .and_then(|u| u.as_str())
                .or_else(|| value.as_str())
                .filter(|u| !u.is_empty()),
            raw,
        ),
    };
    if user.is_some_and(|u| !endpoint(u) || u.contains(['@', ':', '[', ']'])) {
        return Err(Refusal::Invalid);
    }
    let (host, inline) = match host.rsplit_once(':') {
        Some((h, p)) if !h.contains(':') || h.ends_with(']') => {
            if !p.bytes().all(|c| c.is_ascii_digit()) {
                return Err(Refusal::Invalid);
            }
            (h, Some(p.parse::<u16>().map_err(|_| Refusal::Invalid)?))
        }
        _ => (host, None),
    };
    let explicit = value
        .get("port")
        .map(|v| {
            v.as_u64()
                .and_then(|p| u16::try_from(p).ok())
                .ok_or(Refusal::Invalid)
        })
        .transpose()?;
    let port = explicit.or(inline).or(target.port);
    if port == Some(0) || inline == Some(0) {
        return Err(Refusal::Invalid);
    }
    let host = validated_host(host, sftp)?;
    Ok((
        user.map_or_else(|| host.clone(), |u| format!("{u}@{host}")),
        port,
    ))
}
fn validated_host(host: &str, brackets: bool) -> Result<String, Refusal> {
    if !endpoint(host) || host.contains('@') {
        return Err(Refusal::Invalid);
    }
    if !host.contains([':', '[', ']']) {
        return Ok(host.into());
    }
    let addr = host
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(host);
    let ip = match addr.split_once('%') {
        Some((_, zone)) if zone.is_empty() || zone.contains(['%', ':']) => {
            return Err(Refusal::Invalid);
        }
        Some((ip, _)) => ip,
        None => addr,
    };
    if ip.parse::<std::net::Ipv6Addr>().is_err() || addr.contains(['[', ']']) {
        return Err(Refusal::Invalid);
    }
    Ok(if brackets {
        format!("[{addr}]")
    } else {
        addr.into()
    })
}
fn forward_host(host: &str, local: bool) -> Result<&str, Refusal> {
    match host {
        "localhost" => Ok(host),
        "::1" | "[::1]" => Ok(if local { "[::1]" } else { "localhost" }),
        _ if host
            .parse::<std::net::Ipv4Addr>()
            .is_ok_and(|ip| ip.is_loopback()) =>
        {
            Ok(host)
        }
        _ => Err(Refusal::Invalid),
    }
}
impl Client {
    /// Explicit human request for saved forwards on one target. Do not start
    /// tunnels as a side effect of connecting, or for other destinations.
    pub fn forwards(
        &self,
        prefs: &serde_json::Value,
        id: &str,
        caller: Caller,
    ) -> Result<Vec<LaunchSpec>, Refusal> {
        caller.person()?;
        let mut locals = std::collections::BTreeSet::new();
        prefs["ssh"]["port_forwards"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|r| r["target"] == id)
            .map(|row| {
                let port = |key: &str| {
                    row.get(key)
                        .or_else(|| row.get(format!("{key}_port")))
                        .and_then(|v| v.as_u64())
                        .and_then(|v| u16::try_from(v).ok())
                        .ok_or(Refusal::Invalid)
                };
                let local = port("local")?;
                if !locals.insert(local) {
                    return Err(Refusal::Occupied);
                }
                let address = |key: &str, alias: &str| match row.get(key).or_else(|| row.get(alias))
                {
                    None => Ok("127.0.0.1"),
                    Some(v) => v.as_str().ok_or(Refusal::Invalid),
                };
                let bind = address("local_bind", "bind")?;
                let remote_host = address("remote_host", "host")?;
                self.plan_at(
                    prefs,
                    id,
                    caller,
                    Mode::Forward {
                        local,
                        remote: port("remote")?,
                    },
                    format!(
                        "{:x}",
                        u128::from_be_bytes(super::random()?[..16].try_into().unwrap())
                    ),
                    (bind, remote_host),
                )
            })
            .collect()
    }
    /// Targets are resolved by the daemon, not supplied in a terminal request.
    pub fn plan(
        &self,
        id: &str,
        caller: Caller,
        mode: Mode,
        token: String,
    ) -> Result<LaunchSpec, Refusal> {
        self.plan_with(&crate::catalog::settings::global(), id, caller, mode, token)
    }
    /// `prefs` is the trusted host's resolved agents table, never client input.
    pub fn plan_with(
        &self,
        prefs: &serde_json::Value,
        id: &str,
        caller: Caller,
        mode: Mode,
        token: String,
    ) -> Result<LaunchSpec, Refusal> {
        if matches!(mode, Mode::SavedForwards) {
            let mut plans = self.forwards(prefs, id, caller)?.into_iter();
            let mut spec = plans.next().ok_or(Refusal::Invalid)?;
            spec.launch_token = token;
            let offset = spec
                .args
                .iter()
                .position(|a| a == "-L")
                .ok_or(Refusal::Invalid)?
                + 2;
            let mut extra = Vec::new();
            for plan in plans {
                let value = plan.args.get(offset - 1).ok_or(Refusal::Invalid)?;
                if plan.program != spec.program
                    || plan.args[..offset - 1] != spec.args[..offset - 1]
                    || plan.args[offset..] != spec.args[offset..]
                {
                    return Err(Refusal::Invalid);
                }
                extra.extend(["-L".to_owned(), value.clone()]);
            }
            spec.args.splice(offset..offset, extra);
            return Ok(spec);
        }
        self.plan_at(prefs, id, caller, mode, token, ("127.0.0.1", "127.0.0.1"))
    }
    fn plan_at(
        &self,
        prefs: &serde_json::Value,
        id: &str,
        caller: Caller,
        mode: Mode,
        token: String,
        (bind, remote_host): (&str, &str),
    ) -> Result<LaunchSpec, Refusal> {
        let ssh = &prefs["ssh"];
        let setting = |key: &str| ssh[key].as_str().filter(|v| !v.is_empty());
        let t = self.targets.get(id).ok_or(Refusal::Invalid)?;
        let saved = HostRecord::load(&self.state, id)?;
        let saved_target = saved.as_ref().map(HostRecord::target);
        let t = saved_target.as_ref().unwrap_or(t);
        if !endpoint(
            t.destination
                .strip_prefix("ssh://")
                .unwrap_or(&t.destination),
        ) || t.port == Some(0)
            || t.jump.as_deref().is_some_and(|j| !endpoint(j))
        {
            return Err(Refusal::Invalid);
        }
        let jump = t.jump.as_deref().or_else(|| setting("target_jump_host"));
        if jump.is_some_and(|j| !endpoint(j) || HostRecord::parse(j).is_err()) {
            return Err(Refusal::Invalid);
        }
        let sftp = matches!(mode, Mode::Sftp);
        let pref = if saved.is_some() {
            &serde_json::Value::Null
        } else {
            &ssh["target_connection_identity"]
        };
        let (destination, port) = identity(t, pref, sftp)?;
        let binary = std::env::var("VIBE_SSH_BINARY")
            .unwrap_or_else(|_| setting("native_client_binary").unwrap_or("ssh").into());
        let program = if sftp {
            std::env::var("VIBE_SFTP_BINARY").unwrap_or_else(|_| {
                if let Some(path) = setting("native_sftp_binary") {
                    return path.into();
                }
                PathBuf::from(&binary)
                    .with_file_name(if self.platform == Platform::Windows {
                        "sftp.exe"
                    } else {
                        "sftp"
                    })
                    .to_string_lossy()
                    .into_owned()
            })
        } else {
            binary
        };
        if program.is_empty() {
            return Err(Refusal::Invalid);
        }
        let mut args = vec!["-o".into(), "UpdateHostKeys=no".into()];
        let stdio = if let Mode::Plain { rows, cols } = mode {
            caller.person()?;
            if saved.as_ref().is_some_and(|r| r.strict_host_key) {
                args.extend(["-o".into(), "StrictHostKeyChecking=yes".into()]);
            }
            if rows == 0 || cols == 0 {
                return Err(Refusal::Invalid);
            }
            StdioMode::Pty {
                rows,
                cols,
                encoding: "utf-8".into(),
            }
        } else {
            let root = self.state.to_str().ok_or(Refusal::Invalid)?;
            if !self.state.is_absolute() || root.contains(['"', '\n', '\r', '$']) {
                return Err(Refusal::Invalid);
            }
            let root = root.replace('\\', "/").replace('%', "%%");
            for opt in [
                "ForwardAgent=no".into(),
                "StrictHostKeyChecking=yes".into(),
                format!(
                    "UserKnownHostsFile=\"{root}/known_hosts\" ~/.ssh/known_hosts ~/.ssh/known_hosts2"
                ),
            ] {
                args.extend(["-o".into(), opt])
            }
            if self.platform.reuse(
                self.reuse
                    .or_else(|| prefs["hosts"]["ssh_connection_reuse"].as_bool()),
            ) == Some(true)
                && !matches!(mode, Mode::Forward { .. })
            {
                args.extend([
                    "-o".into(),
                    "ControlMaster=auto".into(),
                    "-o".into(),
                    format!("ControlPath=\"{root}/cm-%C\""),
                    "-o".into(),
                    "ControlPersist=60".into(),
                ]);
            } else {
                args.extend(["-o".into(), "ControlPath=none".into()])
            }
            if let Mode::Forward { local, remote } = mode {
                caller.person()?;
                let bind = forward_host(bind, true)?;
                let remote_host = forward_host(remote_host, false)?;
                if local == 0 || remote == 0 {
                    return Err(Refusal::Invalid);
                }
                args.extend([
                    "-N".into(),
                    "-o".into(),
                    "ExitOnForwardFailure=yes".into(),
                    "-L".into(),
                    format!("{bind}:{local}:{remote_host}:{remote}"),
                ]);
            }
            StdioMode::Pipes
        };
        if let Some(h) = &t.unclaimed_hostname {
            if !endpoint(h) || h.contains('@') {
                return Err(Refusal::Invalid);
            }
            args.extend(["-o".into(), format!("Hostname={}", h.replace('%', "%%"))]);
        }
        if let Some(port) = port {
            args.extend([if sftp { "-P" } else { "-p" }.into(), port.to_string()]);
        }
        if let Some(path) = t
            .identity_file
            .as_deref()
            .or_else(|| setting("target_identity_file"))
        {
            if path.eq_ignore_ascii_case("none") {
                args.extend(["-o".into(), "IdentityFile=none".into()])
            } else {
                args.extend(["-i".into(), path.to_owned()])
            }
        }
        if let Some(jump) = jump {
            args.extend(["-J".into(), jump.to_owned()]);
        }
        args.extend(["--".into(), destination]);
        Ok(LaunchSpec {
            program,
            args,
            env: BTreeMap::new(),
            policy: EnvPolicy::AllowList(
                [
                    "PATH",
                    "HOME",
                    "SSH_AUTH_SOCK",
                    "TERM",
                    "SYSTEMROOT",
                    "USERPROFILE",
                ]
                .map(str::to_owned)
                .into(),
            ),
            cwd: self.state.clone(),
            launch_token: token,
            host_target: HostId("local".into()),
            prompt: PromptChannel::None,
            stdio,
        })
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum Prompt {
    Refuse,
    Touch(&'static str),
    MaskedPassword,
    MaskedCode,
    MaskedPin,
}
pub fn classify(question: &str, ru: bool) -> Prompt {
    let q = question.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| q.contains(w));
    if has(&[
        "fingerprint",
        "authenticity",
        "host key",
        "hostkey",
        "host identification",
        "yes/no",
        "continue connecting",
        "known_hosts",
        "ключ хоста",
        "отпечаток",
    ]) {
        Prompt::Refuse
    } else if has(&["presence", "touch", "коснитесь"]) {
        Prompt::Touch(if ru {
            "Коснитесь ключа безопасности"
        } else {
            "Touch security key"
        })
    } else if q.contains("pin") {
        Prompt::MaskedPin
    } else if has(&["otp", "code", "mfa", "код"]) {
        Prompt::MaskedCode
    } else if has(&["password", "passphrase", "пароль"]) {
        Prompt::MaskedPassword
    } else {
        Prompt::Refuse
    }
}
#[derive(Default)]
pub struct Reconnect {
    step: usize,
    hold: bool,
    transient: bool,
}
impl Reconnect {
    /// Only SSH uses this launch policy; relay backoff shares the timer but
    /// must not inherit SSH-specific opt-outs.
    pub fn startup(&mut self, prefs: &serde_json::Value) -> Option<u64> {
        if prefs["hosts"]["ssh_reconnect_on_launch"] == false {
            self.stop();
            return None;
        }
        self.dropped();
        self.wake()
    }
    pub fn dropped(&mut self) {
        if !self.hold {
            self.transient = true
        }
    }
    pub fn delay_secs(&mut self) -> Option<u64> {
        if self.hold || !self.transient {
            return None;
        }
        let d = *[1, 2, 4, 8, 16].get(self.step)?;
        self.step += 1;
        Some(d)
    }
    pub fn wake(&mut self) -> Option<u64> {
        if self.transient && !self.hold {
            self.step = 0;
            Some(0)
        } else {
            None
        }
    }
    /// Manual disconnect, sleeping VM, disabled reconnect or permanent rejection.
    pub fn stop(&mut self) {
        self.hold = true;
        self.transient = false
    }
    pub fn connected(&mut self) {
        *self = Self::default()
    }
}

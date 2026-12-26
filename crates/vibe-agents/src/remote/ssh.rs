#![deny(unsafe_code)]
use super::{Caller, Refusal};
use crate::{
    HostId,
    launch_seam::{EnvPolicy, LaunchSpec, PromptChannel, StdioMode},
};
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
    Sftp,
    Forward { local: u16, remote: u16 },
    Plain { rows: u16, cols: u16 },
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
impl Client {
    /// Targets are resolved by the daemon, not supplied in a terminal request.
    pub fn plan(
        &self,
        id: &str,
        caller: Caller,
        mode: Mode,
        token: String,
    ) -> Result<LaunchSpec, Refusal> {
        let t = self.targets.get(id).ok_or(Refusal::Invalid)?;
        if !endpoint(&t.destination)
            || t.port == Some(0)
            || t.jump.as_deref().is_some_and(|j| !endpoint(j))
        {
            return Err(Refusal::Invalid);
        }
        let sftp = matches!(mode, Mode::Sftp);
        let binary = std::env::var("VIBE_SSH_BINARY").unwrap_or_else(|_| "ssh".into());
        let program = if sftp {
            std::env::var("VIBE_SFTP_BINARY").unwrap_or_else(|_| {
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
            if self.platform.reuse(self.reuse) == Some(true)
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
                if local == 0 || remote == 0 {
                    return Err(Refusal::Invalid);
                }
                args.extend([
                    "-N".into(),
                    "-o".into(),
                    "ExitOnForwardFailure=yes".into(),
                    "-L".into(),
                    format!("127.0.0.1:{local}:127.0.0.1:{remote}"),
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
        if let Some(port) = t.port {
            args.extend([if sftp { "-P" } else { "-p" }.into(), port.to_string()]);
        }
        if let Some(path) = &t.identity_file {
            if path.eq_ignore_ascii_case("none") {
                args.extend(["-o".into(), "IdentityFile=none".into()])
            } else {
                args.extend(["-i".into(), path.clone()])
            }
        }
        if let Some(jump) = &t.jump {
            args.extend(["-J".into(), jump.clone()]);
        }
        args.extend(["--".into(), t.destination.clone()]);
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

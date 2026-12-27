#![deny(unsafe_code)]
//! Host policy state, independent of OS sidecar implementations.
pub mod emulator;
mod input;
pub use input::*;
mod keys;
mod queue;
pub use keys::*;
pub use queue::*;
use std::collections::HashSet;
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Disabled,
    Blocked,
    Locked,
    Elevated,
    Shortcut(&'static str),
    BackgroundUnavailable,
    AskRead,
    AskControl,
    Waiting,
    Invalid,
    Timeout,
    Crashed,
    Cancelled,
    VerificationFailed,
    Unsupported,
    UnknownCaller,
}
#[derive(Default)]
pub struct Target {
    pub locked: bool,
    pub elevated: bool,
    pub secure: bool,
    pub security_dialog: bool,
    pub hosts_client: bool,
    pub background: bool,
    pub running: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action<'a> {
    Read,
    Launch,
    Input,
    Keys(Os, &'a str),
    MiddleClick,
}
pub struct Request<'a> {
    pub agent: &'a str,
    pub app: &'a str,
    pub turn: u64,
    pub action: Action<'a>,
    pub activate: bool,
    pub allow_system_shortcut: bool,
}
/// Constructed only by the interactive host for this request, never from RPC data.
#[derive(Default)]
pub struct Consent {
    pub read: bool,
    pub always_read: bool,
    pub control: bool,
    pub foreground: bool,
    pub shortcut: bool,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Mode {
    AlreadyRunning,
    Background,
    Foreground,
}
#[derive(Default)]
pub struct Policy {
    enabled: bool,
    hidden: HashSet<String>,
    visible: HashSet<String>,
    reads: HashSet<(String, String, Option<u64>)>,
    controls: HashSet<(String, String, u64)>,
    last_input: Option<u64>,
    pub queue: Queue,
}
fn identity(app: &str) -> String {
    app.rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .to_lowercase()
        .trim_end_matches(".desktop")
        .trim_end_matches(".exe")
        .trim_end_matches(".app")
        .replace([' ', '-', '_'], "")
}
fn fixed(app: &str) -> bool {
    app.is_empty()
        || [
            "vibevm",
            "securityagent",
            "keychainprompt",
            "uac",
            "consent",
            "polkit",
            "xdgdesktopportal",
            "privacy&security",
            "authdialog",
        ]
        .iter()
        .any(|id| app.contains(id))
}
impl Policy {
    pub fn interactive_enable(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.queue.reset();
            self.controls.clear();
            self.reads.clear()
        }
    }
    pub fn configure_hidden(
        &mut self,
        app: &str,
        hide: bool,
        confirmed: bool,
    ) -> Result<(), Error> {
        let id = identity(app);
        if hide {
            self.visible.remove(&id);
            self.hidden.insert(id);
        } else if confirmed && !fixed(&id) {
            self.hidden.remove(&id);
            self.visible.insert(id);
        } else {
            return Err(Error::Blocked);
        }
        Ok(())
    }
    pub fn blocked(&self, app: &str) -> bool {
        let id = identity(app);
        fixed(&id)
            || self.hidden.contains(&id)
            || !self.visible.contains(&id)
                && [
                    "1password",
                    "bitwarden",
                    "dashlane",
                    "lastpass",
                    "nordpass",
                    "protonpass",
                    "keepass",
                    "keeper",
                    "enpass",
                    "applepasswords",
                    "credentialmanager",
                    "kwallet",
                    "seahorse",
                    "passwordsandkeys",
                    "com.apple.passwords",
                    "keychain",
                    "chrome",
                    "firefox",
                    "chromium",
                    "edge",
                    "safari",
                    "brave",
                    "opera",
                    "vivaldi",
                    "browser",
                    "terminal",
                    "iterm",
                    "alacritty",
                    "kitty",
                    "konsole",
                    "xterm",
                    "powershell",
                    "cmd",
                    "wezterm",
                    "ghostty",
                    "warp",
                ]
                .iter()
                .any(|s| id.contains(s))
    }
    pub fn physical_input(&mut self, now: u64) {
        self.last_input = Some(now);
        self.queue.abort()
    }
    pub fn revoke(&mut self, agent: &str, app: &str) {
        self.reads.retain(|(a, b, _)| a != agent || b != app);
        self.controls.retain(|(a, b, _)| a != agent || b != app);
        self.queue.interrupt(agent)
    }
    pub fn discover<T>(&self, probe: impl FnOnce() -> T) -> Result<T, Error> {
        if !self.enabled {
            return Err(Error::Disabled);
        }
        Ok(probe())
    }
    pub fn authorize(
        &mut self,
        r: &Request<'_>,
        now: u64,
        answer: Consent,
        probe: impl FnOnce() -> Target,
    ) -> Result<Mode, Error> {
        if !self.enabled {
            return Err(Error::Disabled);
        }
        if self.blocked(r.app) || r.action == Action::MiddleClick {
            return Err(Error::Blocked);
        }
        if r.app.contains("://") || r.agent.is_empty() {
            return Err(Error::Invalid);
        }
        let t = probe();
        if t.locked {
            return Err(Error::Locked);
        }
        if t.elevated {
            return Err(Error::Elevated);
        }
        if t.hosts_client || t.secure || t.security_dialog {
            return Err(Error::Blocked);
        }
        let read = |turn| (r.agent.to_owned(), r.app.to_owned(), turn);
        if r.action == Action::Read {
            if !self.reads.contains(&read(None)) && !self.reads.contains(&read(Some(r.turn))) {
                if !answer.read && !answer.always_read {
                    return Err(Error::AskRead);
                }
                self.reads
                    .insert(read((!answer.always_read).then_some(r.turn)));
            }
            return Ok(Mode::Background);
        }
        if self
            .last_input
            .is_some_and(|t| now.saturating_sub(t) < 2000)
        {
            return Err(Error::Waiting);
        }
        if let Action::Keys(os, keys) = r.action
            && let Some(effect) = shortcut(os, keys)?
            && !(r.allow_system_shortcut && answer.shortcut)
        {
            return Err(Error::Shortcut(effect));
        }
        if r.action == Action::Launch && t.running && !r.activate {
            return Ok(Mode::AlreadyRunning);
        }
        if r.activate && !answer.foreground || !r.activate && !t.background {
            return Err(Error::BackgroundUnavailable);
        }
        let key = (r.agent.to_owned(), r.app.to_owned(), r.turn);
        if !self.controls.contains(&key) {
            if !answer.control {
                return Err(Error::AskControl);
            }
            self.controls.insert(key);
        }
        Ok(if r.activate {
            Mode::Foreground
        } else {
            Mode::Background
        })
    }
}
#[derive(Clone, Copy)]
pub struct Bounds {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
}
pub struct Node {
    pub app: String,
    pub secure: bool,
    pub role: String,
    pub value: String,
    pub bounds: Bounds,
    pub depth: usize,
}
impl Policy {
    /// Pixel coordinates have already been translated to screenshot space by the provider.
    pub fn snapshot(
        &self,
        nodes: &[Node],
        pixels: &mut [u32],
        width: usize,
    ) -> Result<String, Error> {
        if !self.enabled {
            return Err(Error::Disabled);
        }
        if width == 0 || pixels.len() % width != 0 {
            return Err(Error::Invalid);
        }
        let mut text = String::from("Window\n\n");
        let mut masked = None;
        for (i, n) in nodes.iter().enumerate() {
            if masked.is_some_and(|d| n.depth <= d) {
                masked = None
            }
            if masked.is_some() || n.secure || self.blocked(&n.app) {
                masked.get_or_insert(n.depth);
                let b = n.bounds;
                for row in pixels.chunks_exact_mut(width).skip(b.y).take(b.height) {
                    row.iter_mut().skip(b.x).take(b.width).for_each(|p| *p = 0)
                }
                continue;
            }
            text.push_str(&format!(
                "{}[{i}] {} {:?}\n",
                "\t".repeat(n.depth.min(128)),
                n.role,
                n.value
            ));
        }
        text.push_str("\nEnd\n");
        Ok(text)
    }
}

impl Policy {
    /// Call only after snapshot masking and encoding. Never export while
    /// computer use is disabled, including after a mid-capture revocation.
    pub fn export(
        &self,
        prefs: &serde_json::Value,
        state: &std::path::Path,
        png: &[u8],
        now_ms: u64,
    ) -> Result<crate::browser::snapshot::Capture, Error> {
        if !self.enabled {
            return Err(Error::Disabled);
        }
        crate::browser::snapshot::Capture::write(
            prefs["computer"]["use_screenshot_dir"].as_str(),
            state,
            png,
            now_ms,
        )
        .map_err(|_| Error::Invalid)
    }
}

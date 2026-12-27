#![deny(unsafe_code)]
use super::*;
use vibe_mux::protocol::PaneId;
use vibe_settings::agents::{AgentSettings, Osc52Policy};
#[derive(Default)]
pub(crate) struct Mail {
    pub key: Vec<u8>,
    pub blocked: bool,
    pub command_error: Option<String>,
    pub read_only: bool,
    pub opening: Option<String>,
    pub color: bool,
    pub russian: bool,
    pub frame: String,
    pub effects: Pending,
    pub name: String,
    pub options: Option<String>,
    pub metadata: bool,
    pub counts: (usize, usize),
}
pub(crate) type Mailbox = Arc<Mutex<Mail>>;
#[derive(Clone, Default)]
pub(crate) struct Factory(
    Arc<Mutex<BTreeMap<u64, Weak<Mutex<Mail>>>>>,
    Arc<Mutex<super::super::views::History>>,
    MouseCache,
);
#[derive(Clone, Default)]
struct MouseCache {
    stamp: Vec<Option<(std::time::SystemTime, u64)>>,
    value: Option<bool>,
}
impl Factory {
    pub fn lookup(&self, id: u64) -> io::Result<Mailbox> {
        self.0
            .lock()
            .unwrap()
            .get(&id)
            .and_then(Weak::upgrade)
            .ok_or_else(|| io::Error::other("display unavailable"))
    }
}
impl ClientHostFactory for Factory {
    fn shared_mouse(&self) -> bool {
        true
    }
    fn save_mouse(&mut self, value: Option<bool>) -> io::Result<()> {
        super::super::cli::save_local(&["mouse"], serde_json::json!(value))?;
        self.2 = Default::default();
        Ok(())
    }
    fn snapshot(&self, command: &[String]) {
        if let Some(program) = command.first().filter(|name| super::super::cli::bare(name))
            && let Err(e) = snapshot(program)
        {
            eprintln!("session snapshot: {e}");
        }
    }
    fn mouse_preference(&mut self) -> Option<bool> {
        let Some(path) = super::super::cli::settings_path() else {
            return Some(true);
        };
        let mut paths = vec![path];
        if let Ok(dir) = std::env::current_dir()
            && let Some(root) = dir.ancestors().find(|r| r.join(".git").exists())
        {
            let base = root.join(".vibe");
            paths.extend([base.join("settings.toml"), base.join("settings.local.toml")]);
        }
        let stamp: Vec<_> = paths
            .iter()
            .map(|p| {
                let meta = p.metadata().ok()?;
                Some((meta.modified().ok()?, meta.len()))
            })
            .collect();
        if stamp != self.2.stamp {
            self.2.value = paths.iter().rev().find_map(|p| {
                vibe_settings::vibemux::parse(&std::fs::read_to_string(p).ok()?)
                    .ok()?
                    .get("vibemux")?
                    .get("mouse")?
                    .as_bool()
            });
            self.2.stamp = stamp;
        }
        Some(self.2.value.unwrap_or(true))
    }
    fn create(&mut self, client: ClientId) -> Box<dyn ClientHost> {
        let mailbox = Mailbox::default();
        let mut map = self.0.lock().unwrap();
        map.retain(|_, m| m.strong_count() != 0);
        map.insert(client.0, Arc::downgrade(&mailbox));
        Box::new(Host {
            client,
            clipboard: Default::default(),
            history: self.1.clone(),
            mailbox,
            shell: ShellHost::default(),
            input: InputRouter::new(LeaderKey::CtrlB),
            input_lang: None,
            compositor: Compositor::new(UiTier::T0),
            views: Views::default(),
            previous: None,
            started: false,
        })
    }
}

fn snapshot(program: &str) -> io::Result<()> {
    use std::{fs, io::Write};
    let path = super::super::cli::settings_path().ok_or(io::ErrorKind::InvalidInput)?;
    let dir = path
        .parent()
        .ok_or(io::ErrorKind::InvalidInput)?
        .join("vibemux");
    vibe_mux::private(&dir)?;
    let tmp = dir.join(vibe_mux::nonce()?);
    let mut options = fs::OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.write(true).create_new(true).open(&tmp)?;
    let result = (|| {
        file.write_all(&serde_json::to_vec(
            &serde_json::json!({"program":program}),
        )?)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, dir.join("session.json"))
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

fn save_policy(value: &str) -> io::Result<()> {
    use vibe_settings::{
        agents::{Writer, save_setting},
        loader::Layer,
    };
    let path = super::super::cli::settings_path().ok_or(io::ErrorKind::InvalidInput)?;
    std::fs::create_dir_all(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    save_setting(
        &path,
        Layer::L1,
        Writer::InteractiveTui,
        "agents.osc52_policy",
        value.into(),
    )
    .map_err(io::Error::other)
}
fn policy() -> Osc52Policy {
    let Some(path) = super::super::cli::settings_path() else {
        return Osc52Policy::Ask;
    };
    let source = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Osc52Policy::Ask,
        Err(_) => return Osc52Policy::Deny,
    };
    let Ok(l1) = vibe_settings::vibemux::parse(&source) else {
        return Osc52Policy::Deny;
    };
    let raw = vibe_settings::loader::LayeredRaw {
        l1,
        ..vibe_settings::loader::LayeredRaw::new()
    };
    AgentSettings::resolve(&raw).map_or(Osc52Policy::Deny, |s| s.osc52_policy)
}

#[derive(Default)]
pub(super) struct Clipboard {
    pending: Option<(PaneId, String)>,
    shown: bool,
    invalidate: bool,
}
impl Clipboard {
    pub(super) fn receive(&mut self, pane: PaneId, enabled: bool, write: Option<String>) {
        if !enabled || self.pending.as_ref().is_some_and(|(p, _)| *p != pane) {
            self.invalidate |= self.shown;
            self.pending = None;
            self.shown = false;
        }
        if enabled && self.pending.is_none() {
            self.pending = write.map(|w| (pane, w));
        }
    }
    pub(super) fn confirm(
        &mut self,
        key: &mut Vec<u8>,
        frame: &mut String,
        previous: &mut Option<ratatui_core::buffer::Buffer>,
    ) {
        if std::mem::take(&mut self.invalidate) {
            *previous = None;
        }
        if let Some((_, sequence)) = &self.pending {
            let policy = policy();
            let key_text = std::str::from_utf8(key).unwrap_or_default();
            let once = self.shown && matches!(key_text, "y" | "Y" | "д" | "Д");
            let always = self.shown && matches!(key_text, "a" | "A" | "в" | "В");
            let answer =
                once || always || self.shown && matches!(key_text, "n" | "N" | "н" | "Н" | "\x1b");
            if policy == Osc52Policy::Ask && !answer {
                return;
            }
            if policy == Osc52Policy::Allow
                || (policy == Osc52Policy::Ask && (once || always && save_policy("allow").is_ok()))
            {
                frame.push_str(sequence);
            }
            if answer {
                key.clear();
            }
            if self.shown {
                *previous = None;
            }
            self.pending = None;
            self.shown = false;
        }
    }
    pub(super) fn prompt(&mut self, lang: UiLang, frame: &mut String) {
        if let Some((pane, _)) = &self.pending
            && (!self.shown || !frame.is_empty())
        {
            let text = match lang {
                UiLang::Ru => format!(
                    "Окно {pane}: записать в буфер обмена? [д] Разрешить · [в] Всегда разрешать · [н] Запретить"
                ),
                UiLang::En => format!(
                    "Pane {pane}: write to clipboard? [y] Allow · [a] Always allow · [n] Deny"
                ),
            };
            frame.push_str(&format!("\x1b7\x1b[H\x1b[7m{text}\x1b[0m\x1b8"));
            self.shown = true;
        }
    }
}

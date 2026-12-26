#![deny(unsafe_code)]
use super::*;
use vibe_mux::protocol::PaneId;
use vibe_settings::agents::{AgentSettings, Osc52Policy};
#[derive(Default)]
pub(crate) struct Mail {
    pub key: Vec<u8>,
    pub blocked: bool,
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
    stamp: Option<(std::time::SystemTime, u64)>,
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
    fn mouse_preference(&mut self) -> Option<bool> {
        let path = super::super::cli::settings_path()?;
        let metadata = match path.metadata() {
            Ok(m) => m,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                self.2 = Default::default();
                return None;
            }
            Err(_) => return self.2.value,
        };
        let stamp = metadata.modified().ok().map(|t| (t, metadata.len()));
        if (stamp.is_none() || stamp != self.2.stamp)
            && let Ok(source) = std::fs::read_to_string(path)
            && let Ok(l1) = vibe_settings::vibemux::parse(&source)
        {
            self.2.value = l1
                .get("vibemux")
                .and_then(|v| v.get("mouse"))
                .and_then(|v| v.as_bool());
            self.2.stamp = stamp;
        }
        self.2.value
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
            let answer = self.shown && matches!(key.as_slice(), b"y" | b"n" | b"\x1b");
            if policy == Osc52Policy::Ask && !answer {
                return;
            }
            if policy == Osc52Policy::Allow || (policy == Osc52Policy::Ask && key == b"y") {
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
    pub(super) fn prompt(&mut self, frame: &mut String) {
        if let Some((pane, _)) = &self.pending
            && (!self.shown || !frame.is_empty())
        {
            frame.push_str(&format!(
                "\x1b7\x1b[H\x1b[7mPane {pane}: write to clipboard? [y/n]\x1b[0m\x1b8"
            ));
            self.shown = true;
        }
    }
}

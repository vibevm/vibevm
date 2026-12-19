#![deny(unsafe_code)]
use super::super::log::live_keys::LiveKeys;
use super::*;
use vibe_actions::Keymap;

pub(super) const GROUP: &str = "vibe.network";
impl TgState {
    pub(in crate::commands::workspace_tui) fn set_keymap(
        &mut self,
        defaults: &Keymap,
        effective: &Keymap,
    ) {
        self.keys = LiveKeys::new(GROUP, defaults, effective);
    }
    pub(super) fn shortcut(&self, name: &str, fallback: &str) -> String {
        self.keys.label(GROUP, name, fallback)
    }
}

#[test]
fn live_shortcut_dispatch_and_label() {
    use ratatui_core::{buffer::Buffer, layout::Rect};
    use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    let mut state: TgState = Default::default();
    let (defaults, effective) = super::super::log::live_keys::rebound(GROUP, "filter");
    state.set_keymap(&defaults, &effective);
    let key = KeyEvent::new(KeyCode::Char('/'), KeyModifiers::NONE);
    state.handle(key, UiLang::En);
    assert!(!state.filter_active);
    let area = Rect::new(0, 0, 180, 28);
    let mut buf = Buffer::empty(area);
    state.draw(area, &mut buf, &Theme::default(), UiLang::En);
    let text = buf
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect::<String>();
    assert!(
        text.contains("F12: Filter") && !text.contains("/: Filter"),
        "{text}"
    );
    let key = KeyEvent::new(KeyCode::F(12), KeyModifiers::NONE);
    state.handle(key, UiLang::En);
    assert!(state.filter_active);
}

use ratatui_crossterm::crossterm::event::{KeyCode, KeyModifiers};
impl TgState {
    fn context_group(&self) -> &'static str {
        match self.selected_node() {
            Some(NetworkNode::TelegramAccount(_)) => "vibe.network.account",
            Some(NetworkNode::SpotRepo(..)) => "vibe.network.spot",
            Some(NetworkNode::Provider(TransportKind::Torrent)) => "vibe.network.torrent",
            Some(NetworkNode::TorrentItem(_)) => "vibe.network.item",
            _ => GROUP,
        }
    }
    pub(super) fn translate(&self, key: KeyEvent) -> Option<KeyEvent> {
        if self.captures_keys() {
            return Some(key);
        }
        let group = self.context_group();
        self.keys.event(key, |addr| {
            if addr.group() == GROUP {
                match addr.name() {
                    "login" | "check" | "start" | "stop" | "stop.all" | "pin" | "social"
                    | "clear" => group == GROUP,
                    _ => true,
                }
            } else {
                addr.group() == group
            }
        })
    }
    fn action_for(group: &'static str, key: &str) -> Option<(&'static str, &'static str)> {
        let name = match (group, key) {
            ("vibe.network.account", "d") => "default",
            ("vibe.network.account", "s") => "status",
            ("vibe.network.account", "n") => "rename",
            ("vibe.network.account", "c") => "create",
            ("vibe.network.account", "x") => "remove",
            ("vibe.network.account", "X") => "revoke",
            ("vibe.network.spot", "s") => "share",
            ("vibe.network.spot", "b") => "bind",
            ("vibe.network.spot", "t") => "toggle",
            ("vibe.network.spot", "i") => "info",
            ("vibe.network.torrent", "d") => "dht",
            ("vibe.network.torrent", "u") => "utp",
            ("vibe.network.torrent", "U") => "upnp",
            ("vibe.network.torrent", "t") => "tracker",
            ("vibe.network.item", "p") => "pause",
            ("vibe.network.item", "s") => "magnet",
            ("vibe.network.item", "x") => "remove",
            _ => {
                return Some((
                    GROUP,
                    match key {
                        "R" => "reload",
                        "l" => "login",
                        "S" => "check",
                        "D" | "m" => "start",
                        "K" => "stop",
                        "X" => "stop.all",
                        "P" => "pin",
                        "u" => "social",
                        "a/F2" | "F2" => "menu",
                        "f" => "rebind",
                        "Enter" => "open",
                        "Space" | "Пробел" | " " => "fold",
                        "/" => "filter",
                        "Tab" => "pane",
                        "q" => "quit",
                        "?" => "help",
                        _ => return None,
                    },
                ));
            }
        };
        Some((group, name))
    }
    pub(super) fn chip_key(&self, code: KeyCode) -> Option<KeyEvent> {
        let key = KeyEvent::new(code, KeyModifiers::NONE);
        let token = match code {
            KeyCode::Char(c) => c.to_string(),
            KeyCode::F(2) => "F2".into(),
            KeyCode::Enter => "Enter".into(),
            KeyCode::Tab => "Tab".into(),
            _ => return Some(key),
        };
        if let Some((group, name)) = Self::action_for(self.context_group(), &token) {
            self.keys.primary(group, name, key)
        } else {
            Some(key)
        }
    }
    pub(super) fn legend(&self, text: &str) -> String {
        let group = self.context_group();
        text.split(" · ")
            .map(|part| {
                let Some((key, desc)) = part.split_once(' ') else {
                    return part.to_owned();
                };
                let label = if key == "D/K" {
                    format!(
                        "{}/{}",
                        self.shortcut("start", "D"),
                        self.shortcut("stop", "K")
                    )
                } else if let Some((group, name)) = Self::action_for(group, key) {
                    self.keys.label(group, name, key)
                } else {
                    return part.to_owned();
                };
                format!("{label} {desc}")
            })
            .collect::<Vec<_>>()
            .join(" · ")
    }
}

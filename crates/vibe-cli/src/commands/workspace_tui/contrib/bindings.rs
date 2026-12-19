#![deny(unsafe_code)]
use super::super::log::live_keys::LiveKeys;
use super::*;
use vibe_actions::Keymap;

pub(super) const GROUP: &str = "vibe.contrib";
impl ContribState {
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
    let mut state: ContribState = Default::default();
    let (defaults, effective) = super::super::log::live_keys::rebound(GROUP, "filter");
    state.set_keymap(&defaults, &effective);
    let key = KeyEvent::new(KeyCode::Char('/'), KeyModifiers::NONE);
    state.handle(key, UiLang::En);
    assert!(!state.searching);
    let area = Rect::new(0, 0, 180, 28);
    let mut buf = Buffer::empty(area);
    state.draw(area, &mut buf, &Theme::default(), UiLang::En);
    let text = buf
        .content()
        .chunks(usize::from(area.width))
        .nth(25)
        .unwrap()
        .iter()
        .map(|cell| cell.symbol())
        .collect::<String>();
    assert!(text.trim().is_empty(), "{text}");
    let key = KeyEvent::new(KeyCode::F(12), KeyModifiers::NONE);
    state.handle(key, UiLang::En);
    assert!(state.searching);
    state.draw(area, &mut buf, &Theme::default(), UiLang::En);
    let active: String = (0..area.width).map(|x| buf[(x, 25)].symbol()).collect();
    assert!(
        active.starts_with("F12 |") && !active.contains("/ "),
        "{active}"
    );
}

impl ContribState {
    pub(super) fn legend(&self, text: &str) -> String {
        text.split(" · ")
            .map(|part| {
                let (key, description) = part.split_once(' ').unwrap();
                let key = key
                    .split('/')
                    .map(|key| {
                        self.shortcut(
                            match key {
                                "Tab" => "pane",
                                "Space" => "mark",
                                "a" => "all",
                                "u" => "clear",
                                "P" => "deploy",
                                "e" => "edit",
                                "t" => "tree",
                                "f" => "files",
                                "w" => "worktrees",
                                "+" => "add",
                                "n" => "new",
                                "r" => "rename",
                                "x" => "remove",
                                "X" => "delete",
                                "m" => "members",
                                "d" => "default",
                                "z" => "fold",
                                _ => return key.to_owned(),
                            },
                            key,
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("/");
                format!("{key} {description}")
            })
            .collect::<Vec<_>>()
            .join(" · ")
    }
}

#[test]
fn unbound_commands_stay_literal_in_filter() {
    use ratatui_crossterm::crossterm::event::{KeyCode, KeyModifiers};
    let mut state = ContribState::default();
    let (defaults, _) = super::super::log::live_keys::rebound(GROUP, "new");
    let key = KeyEvent::new(KeyCode::Char('т'), KeyModifiers::NONE);
    state.set_keymap(&defaults, &defaults);
    state.handle(key, UiLang::Ru);
    assert!(state.modal.take().is_some());
    state.set_keymap(&defaults, &Keymap::new());
    state.handle(key, UiLang::Ru);
    assert!(state.modal.is_none());
    assert_eq!(state.shortcut("new", "n"), "—");
    state.searching = true;
    state.handle(key, UiLang::Ru);
    assert_eq!(state.filter, "т");
}

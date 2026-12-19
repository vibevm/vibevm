#![deny(unsafe_code)]
use super::super::log::live_keys::LiveKeys;
use super::*;
use vibe_actions::Keymap;

pub(super) const GROUP: &str = "vibe.log";
impl LogScreenState {
    pub(in crate::commands::workspace_tui) fn set_keymap(
        &mut self,
        defaults: &Keymap,
        effective: &Keymap,
    ) {
        self.comparison.set_keymap(defaults, effective);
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
    let mut state: LogScreenState = Default::default();
    let (defaults, effective) = super::super::log::live_keys::rebound(GROUP, "filter");
    state.set_keymap(&defaults, &effective);
    let key = KeyEvent::new(KeyCode::Char('/'), KeyModifiers::NONE);
    state.handle(&Event::Key(key), false, UiLang::En);
    assert!(!state.overlay.is_some());
    let area = Rect::new(0, 0, 180, 28);
    let mut buf = Buffer::empty(area);
    state.draw(area, &mut buf, &Theme::default(), UiLang::En);
    let text = buf
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect::<String>();
    assert!(
        text.contains("F12") && !text.contains("/: filter"),
        "{text}"
    );
    let key = KeyEvent::new(KeyCode::F(12), KeyModifiers::NONE);
    state.handle(&Event::Key(key), false, UiLang::En);
    assert!(state.overlay.is_some());
}

impl LogScreenState {
    pub(super) fn translate(&self, k: KeyEvent) -> Option<KeyEvent> {
        match &self.overlay {
            Some(Overlay::RebaseEditor(m)) if m.editing.is_none() => {
                self.keys.event(k, |a| a.group() == "vibe.log.rebase")
            }
            Some(Overlay::HistoryDanger(m)) if matches!(m.op, history_ops::Rewrite::Reset(_)) => {
                self.keys.event(k, |a| a.group() == "vibe.log.reset")
            }
            Some(_) => Some(k),
            None => self.keys.event(k, |a| match a.group() {
                GROUP => a.name() != "drop" || self.focus != Pane::Branches,
                "vibe.log.branches" => self.focus == Pane::Branches,
                _ => false,
            }),
        }
    }
    pub(super) fn log_label(&self, key: &str) -> String {
        let name = match key {
            "F2" => "menu",
            "F3" => "diff",
            "F4" => "files",
            "F8" => "drop",
            "Tab" => "next",
            "Enter" => "details",
            "b" => "branches",
            "f" => "family",
            "/" => "filter",
            "Ctrl+G" => "goto",
            "t" => "tag",
            "Ctrl+Z" => "undo",
            "y" => "copy",
            "c" => "cherry",
            "x" => "reset",
            "Ctrl+Shift+K" => "push",
            "v" => "error",
            _ => return key.into(),
        };
        self.shortcut(name, key)
    }
    pub(super) fn live_bar(&self, bar: &str) -> String {
        bar.split(" · ")
            .map(|part| {
                let Some((key, desc)) = part.split_once(": ") else {
                    return part.to_owned();
                };
                let label = match &self.overlay {
                    Some(Overlay::RebaseEditor(_)) => self.keys.label(
                        "vibe.log.rebase",
                        match key {
                            "Space" | "Пробел" => "action",
                            "Tab" => "preview",
                            "Ctrl+S" => "apply",
                            _ => "cancel",
                        },
                        key,
                    ),
                    Some(Overlay::HistoryDanger(m))
                        if matches!(m.op, history_ops::Rewrite::Reset(_))
                            && matches!(key, "Space" | "Пробел") =>
                    {
                        self.keys.label("vibe.log.reset", "force", key)
                    }
                    Some(_) => key.into(),
                    None if key == "F8" && self.focus == Pane::Branches => {
                        self.keys.label("vibe.log.branches", "delete", key)
                    }
                    None => self.log_label(key),
                };
                format!("{label}: {desc}")
            })
            .collect::<Vec<_>>()
            .join(" · ")
    }
    pub(super) fn live_notice(&self, text: &str) -> String {
        let Some((notice, hints)) = text.split_once(" · ") else {
            return text.into();
        };
        format!(
            "{notice} · {}",
            hints
                .split(" · ")
                .map(|part| match part.split_once(": ") {
                    Some((key, desc)) if matches!(key, "Ctrl+Z" | "F2" | "v") =>
                        format!("{}: {desc}", self.log_label(key)),
                    _ => part.to_owned(),
                })
                .collect::<Vec<_>>()
                .join(" · ")
        )
    }
}

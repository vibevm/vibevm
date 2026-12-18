#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::{
    keymap_bridge,
    ui::editor::{command::EditorCommand, keymap::Keymap as EditorMap},
};
use ratatui_crossterm::crossterm::event::{Event, KeyEvent, KeyEventKind, KeyModifiers as M};
use std::sync::LazyLock;
use vibe_actions::{Key, KeyCode, KeyModifiers, Match};

// Standalone surfaces have no WorkspaceApp. Project the same defaults once,
// keeping the existing base-mode dispatchers and their own enablement gates.
static DEFAULTS: LazyLock<Keymap> = LazyLock::new(|| WorkspaceActionBundle::build().keymap);
pub(crate) fn surface_keymap(addresses: impl Iterator<Item = &'static str>) -> Keymap {
    let mut km = Keymap::new();
    for uri in addresses {
        let addr = ActionAddr::parse(uri).expect("valid catalogue address");
        for binding in DEFAULTS.bindings_for(&addr) {
            km.bind(
                binding.chord.clone(),
                addr.clone(),
                binding.params.clone(),
                binding.weight,
            );
        }
    }
    km
}

fn command_key(k: KeyEvent) -> Option<Key> {
    if k.modifiers.intersects(M::SUPER | M::META | M::HYPER) {
        return None;
    }
    let mut key = keymap_bridge::event_to_key(&Event::Key(k))?;
    if let KeyCode::Char(c) = key.code {
        if key.mods == KeyModifiers::SHIFT && matches!(c, '?' | 'C') {
            key.mods = KeyModifiers::NONE;
        }
        if key.mods == KeyModifiers::CTRL && c == 'Z' {
            key.mods = key.mods.with_shift();
        }
        if key.mods.contains(KeyModifiers::SHIFT) {
            key.code = KeyCode::Char(c.to_ascii_uppercase());
        } else if key.mods != KeyModifiers::NONE {
            key.code = KeyCode::Char(c.to_ascii_lowercase());
        }
    }
    Some(key)
}
impl WorkspaceApp {
    pub(in crate::commands::workspace_tui) fn shell_action(
        &self,
        event: &Event,
        double_shift: bool,
    ) -> Option<ActionAddr> {
        let key = if double_shift {
            Key::new(KeyCode::DoubleShift)
        } else {
            let Event::Key(k) = event else { return None };
            command_key(*k)?
        };
        self.global_key(key)
    }
    fn global_key(&self, key: Key) -> Option<ActionAddr> {
        match self.actions.keymap.resolve(&[key], |a| {
            a.group() == "core"
                && match a.name() {
                    "picker" => matches!(
                        self.active,
                        Screen::Tree | Screen::Repos | Screen::Contribute
                    ),
                    "subshell" => self.active.is_slot_screen(),
                    _ => true,
                }
        }) {
            Match::Found(a, _) => Some(a),
            _ => None,
        }
    }
    pub(in crate::commands::workspace_tui) fn header_target(
        &self,
        layout: Option<Screen>,
        action: Option<&str>,
    ) -> Option<Screen> {
        // The physical/layout resolver takes precedence over the printed character.
        let shifted = layout.and_then(|screen| match screen {
            Screen::Projects => Some('1'),
            Screen::Bookmarks => Some('2'),
            Screen::Contribute => Some('3'),
            _ => None,
        });
        let physical = shifted
            .filter(|_| action != Some("cycle"))
            .and_then(|d| self.global_key(Key::char(d).with_mods(KeyModifiers::SHIFT)));
        let name = physical.as_ref().map(ActionAddr::name).or(action)?;
        match name {
            "cycle" => Screen::from_unshifted_digit('1', self.active),
            "next" if !self.active.is_slot_screen() && !self.embedded_focused() => {
                Some(self.active.next(self.tree.is_some()))
            }
            "settings" if !self.active.is_slot_screen() && !self.embedded_focused() => {
                Some(Screen::Settings)
            }
            _ => screen_for_scope(name.strip_prefix("screen.")?),
        }
    }
}

// Text insertion is deliberately not a shortcut. Keep it literal even when
// a command character in another layout would map to a Latin letter.
pub(in crate::commands::workspace_tui) fn editor_action(
    mut event: KeyEvent,
) -> Option<(ActionAddr, Option<EditorCommand>)> {
    static COMMANDS: LazyLock<Vec<EditorCommand>> = LazyLock::new(|| {
        EditorMap::default_editor()
            .bindings()
            .map(|(_, cmd)| cmd)
            .collect()
    });
    event.kind = KeyEventKind::Press;
    let key = command_key(event)?;
    let Match::Found(addr, _) = DEFAULTS.resolve(&[key], |a| a.group() == "vibe.editor") else {
        return None;
    };
    let cmd = COMMANDS
        .iter()
        .copied()
        .find(|&cmd| source::command(cmd).is_some_and(|(id, _, _)| id == addr.name()));
    Some((addr, cmd))
}

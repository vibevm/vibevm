//! Local command adapter shared by the workspace browsers. Text owners bypass it.
#![deny(unsafe_code)]
use crate::commands::{tree::tui::keymap_bridge, workspace_tui::shortcuts_view};
use ratatui_crossterm::crossterm::event::{Event, KeyEvent, KeyModifiers as M};
use vibe_actions::{ActionAddr, Key, KeyCode, KeyModifiers, Keymap, Match};

#[derive(Default)]
pub(crate) struct LiveKeys {
    defaults: Keymap,
    effective: Keymap,
}

impl LiveKeys {
    pub fn new(group: &str, defaults: &Keymap, effective: &Keymap) -> Self {
        let project = |map: &Keymap| {
            let mut out = Keymap::new();
            for b in map.bindings().iter().filter(|b| {
                (group == "vibe.commit" && b.addr.group() == "vibe.diff")
                    || b.addr.group() == group
                    || b.addr
                        .group()
                        .strip_prefix(group)
                        .is_some_and(|tail| tail.starts_with('.'))
            }) {
                out.bind(b.chord.clone(), b.addr.clone(), b.params.clone(), b.weight);
            }
            out
        };
        Self {
            defaults: project(defaults),
            effective: project(effective),
        }
    }

    pub fn event(&self, k: KeyEvent, enabled: impl Fn(&ActionAddr) -> bool) -> Option<KeyEvent> {
        let Some(key) = command_key(k) else {
            return Some(k);
        };
        let old = self.defaults.resolve(&[key], &enabled);
        let new = self.effective.resolve(&[key], enabled);
        if old == new {
            // Preserve aliases with distinct behavior (e.g. Left/Right versus Tab).
            if matches!(old, Match::Found(..))
                && matches!(k.code, ratatui_crossterm::crossterm::event::KeyCode::Char(c) if !c.is_ascii())
            {
                return event(key);
            }
            return Some(k);
        }
        let Match::Found(addr, _) = new else {
            return None;
        };
        event(self.defaults.bindings_for(&addr).first()?.chord[0])
    }

    fn unchanged(&self, addr: &ActionAddr) -> bool {
        self.defaults
            .bindings_for(addr)
            .iter()
            .map(|b| &b.chord)
            .eq(self.effective.bindings_for(addr).iter().map(|b| &b.chord))
    }
    pub fn label(&self, group: &str, name: &str, fallback: &str) -> String {
        let addr = ActionAddr::new(group, name).expect("catalogue action");
        if self.unchanged(&addr) {
            return fallback.to_owned();
        }
        self.effective
            .primary_label(&addr)
            .unwrap_or_else(|| "—".into())
    }

    pub(in crate::commands::workspace_tui) fn labels(
        &self,
        group: &str,
        name: &str,
        fallback: &str,
    ) -> String {
        let addr = ActionAddr::new(group, name).expect("catalogue action");
        if self.unchanged(&addr) {
            return fallback.into();
        }
        let mut bindings = self.effective.bindings_for(&addr);
        if bindings.is_empty() {
            return "—".into();
        }
        bindings.sort_by_key(|b| std::cmp::Reverse(b.weight));
        bindings
            .iter()
            .map(|b| vibe_actions::format_chord(&b.chord))
            .collect::<Vec<_>>()
            .join("/")
    }

    pub fn default_label(&self, group: &str, k: KeyEvent, fallback: &str) -> String {
        let Some(key) = command_key(k) else {
            return fallback.into();
        };
        match self.defaults.resolve(&[key], |a| a.group() == group) {
            Match::Found(addr, _) => self.label(group, addr.name(), fallback),
            _ => fallback.into(),
        }
    }
    pub fn primary(&self, group: &str, name: &str, fallback: KeyEvent) -> Option<KeyEvent> {
        let addr = ActionAddr::new(group, name).expect("catalogue action");
        if self.unchanged(&addr) {
            return Some(fallback);
        }
        event(self.effective.bindings_for(&addr).first()?.chord[0])
    }
}

fn event(key: Key) -> Option<KeyEvent> {
    let Event::Key(k) = shortcuts_view::event(key)? else {
        return None;
    };
    Some(k)
}

// Keep in sync with actions_catalog::dispatch::command_key.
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

#[cfg(test)]
pub(crate) fn rebound(group: &str, name: &str) -> (Keymap, Keymap) {
    use crate::commands::workspace_tui::actions_catalog::WorkspaceActionBundle;
    let bundle = WorkspaceActionBundle::build();
    let addr = ActionAddr::new(group, name).unwrap();
    let mut effective = Keymap::new();
    for b in bundle.keymap.bindings().iter().filter(|b| b.addr != addr) {
        effective.bind(b.chord.clone(), b.addr.clone(), b.params.clone(), b.weight);
    }
    effective.bind(
        vibe_actions::parse_chord("F12").unwrap(),
        addr,
        Default::default(),
        vibe_actions::BUILTIN_DEFAULT_WEIGHT,
    );
    (bundle.keymap, effective)
}

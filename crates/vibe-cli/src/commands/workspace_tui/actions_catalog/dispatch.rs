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
        let stage = &self.roster.pult.stage;
        if self.active == Screen::Agents
            && !self.roster.inbox_active
            && !self.navigation_open()
            && !self.is_selector()
            && !self.roster.pult.other_modal()
            && (stage.captures()
                || (!stage.layout.view.slots.is_empty()
                    && self
                        .user_keymap
                        .effective_keymap()
                        .scoped_stroke(key, "vibe.agents", |n| n == "stage.pane.remove")
                        .is_some()))
        {
            return None;
        }
        self.global_key(key)
    }
    fn global_key(&self, key: Key) -> Option<ActionAddr> {
        match self.user_keymap.effective_keymap().resolve(&[key], |a| {
            a.group() == "core"
                && match a.name() {
                    "return"
                        if key.code == KeyCode::Left
                            && key.mods == KeyModifiers::ALT
                            && (matches!(self.active, Screen::Agents | Screen::Worktrees)
                                || self.file_edit.is_some()) =>
                    {
                        false
                    }
                    "subtab.worktrees" | "screen.branches"
                        if key.mods == KeyModifiers::SHIFT
                            && matches!(key.code, KeyCode::Char('1'..='3')) =>
                    {
                        self.active.digit() == Screen::Worktrees.digit()
                    }
                    "screen.projects" | "screen.bookmarks" | "screen.contributions"
                        if key.mods == KeyModifiers::SHIFT
                            && matches!(key.code, KeyCode::Char('1'..='3')) =>
                    {
                        self.active.digit() == Screen::Projects.digit()
                    }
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
        let shifted = layout
            .and_then(|screen| screen.subtabs().iter().position(|&s| s == screen))
            .and_then(|i| char::from_digit(i as u32 + 1, 10));
        let physical =
            shifted.and_then(|d| self.global_key(Key::char(d).with_mods(KeyModifiers::SHIFT)));
        let name = physical.as_ref().map(ActionAddr::name).or(action)?;
        match name {
            "cycle" => Screen::from_unshifted_digit(Screen::Projects.digit(), self.active),
            "screen.worktrees" => {
                Screen::from_unshifted_digit(Screen::Worktrees.digit(), self.active)
            }
            "subtab.worktrees" => Some(Screen::Worktrees),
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

/// Resolve inner scopes first, including incomplete multi-stroke bindings.
pub(crate) fn resolve_scope_chain(
    scopes: &[&str],
    mut resolve: impl FnMut(&str) -> Match,
) -> Match {
    scopes
        .iter()
        .map(|scope| resolve(scope))
        .find(|m| *m != Match::NoMatch)
        .unwrap_or(Match::NoMatch)
}

pub(crate) fn scope_chain_for<'a>(scope: &'a &str) -> &'a [&'a str] {
    static SOURCE: LazyLock<[&str; 2]> =
        LazyLock::new(|| [SCOPE_SOURCE_EDITOR.id, SCOPE_EDITOR_SHELL.id]);
    static MARKDOWN: LazyLock<[&str; 2]> =
        LazyLock::new(|| [SCOPE_MARKDOWN_EDITOR.id, SCOPE_EDITOR_SHELL.id]);
    match *scope {
        id if id == SCOPE_SOURCE_EDITOR.id => SOURCE.as_slice(),
        id if id == SCOPE_MARKDOWN_EDITOR.id => MARKDOWN.as_slice(),
        _ => std::slice::from_ref(scope),
    }
}

// Text insertion is deliberately not a shortcut. Keep it literal even when
// a command character in another layout would map to a Latin letter.
pub(in crate::commands::workspace_tui) fn editor_action(
    event: KeyEvent,
) -> Option<(ActionAddr, Option<EditorCommand>)> {
    editor_action_for(&DEFAULTS, event)
}
pub(in crate::commands::workspace_tui) fn editor_action_for(
    map: &Keymap,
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
    let resolved = resolve_scope_chain(scope_chain_for(&SCOPE_SOURCE_EDITOR.id), |scope| {
        let group = match scope {
            id if id == SCOPE_SOURCE_EDITOR.id => "vibe.editor",
            id if id == SCOPE_EDITOR_SHELL.id => "vibe.editor.shell",
            _ => return Match::NoMatch,
        };
        map.resolve(&[key], |a| a.group() == group)
    });
    let Match::Found(addr, _) = resolved else {
        return None;
    };
    // The source overlay still consumes the legacy menu identifier. Keep
    // this translation at its boundary, never in the effective keymap.
    if addr.group() == "vibe.editor.shell" && addr.name() == "ribbon.menu" {
        return Some((ActionAddr::new("vibe.editor", "menu").unwrap(), None));
    }
    let cmd = COMMANDS
        .iter()
        .copied()
        .find(|&cmd| source::command(cmd).is_some_and(|(id, _, _)| id == addr.name()));
    Some((addr, cmd))
}

impl WorkspaceApp {
    pub(in crate::commands::workspace_tui) fn local_action(
        &self,
        event: &Event,
        scope: &str,
    ) -> Option<ActionAddr> {
        let Event::Key(k) = event else { return None };
        let key = command_key(*k)?;
        let enabled = |a: &ActionAddr| {
            self.actions
                .registry
                .get(a)
                .is_some_and(|a| a.scope().id == scope)
        };
        match self.user_keymap.effective_keymap().resolve(&[key], enabled) {
            Match::Found(a, _) => Some(a),
            _ => None,
        }
    }
    // The local handlers also implement legacy direct keys, form behavior and
    // enablement checks. Translate only changed bindings at their boundary,
    // never before shell routing or while a modal owns literal input.
    pub(in crate::commands::workspace_tui) fn local_event(
        &self,
        event: &Event,
        scope: &str,
    ) -> Option<Event> {
        let Event::Key(k) = event else {
            return Some(event.clone());
        };
        let Some(key) = command_key(*k) else {
            return Some(event.clone());
        };
        let scopes = scope_chain_for(&scope);
        let resolve = |map: &Keymap| {
            resolve_scope_chain(scopes, |id| {
                map.resolve(&[key], |a| {
                    self.actions
                        .registry
                        .get(a)
                        .is_some_and(|a| a.scope().id == id)
                })
            })
        };
        let old = resolve(&self.actions.keymap);
        let new = resolve(self.user_keymap.effective_keymap());
        if old == new {
            return Some(event.clone());
        }
        let Match::Found(addr, _) = new else {
            return None;
        };
        let binding = self.actions.keymap.bindings_for(&addr).first().copied()?;
        super::super::shortcuts_view::event(binding.chord[0])
    }
}

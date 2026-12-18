#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::keymap_bridge;
use terminal_check::{TerminalDeliverability, check_terminal_deliverability};
use user_keymap::UserKeymapState;
use vibe_actions::{
    BindingValidationError, ConflictKind, Key, KeyCode, KeyModifiers, validate_binding_candidate,
    would_empty_protected,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Command {
    Replace,
    Add,
    Reset,
    Modified,
    Unbind,
    ResetAll,
}

pub(super) enum EditDialog {
    Capture {
        replace: bool,
        preview: Option<Preview>,
    },
    ConfirmReset,
    Refusal(String),
}

pub(super) struct Preview {
    pub key: Key,
    pub messages: Vec<String>,
    pub blocked: bool,
    pub unreliable: bool,
    pub steal: bool,
    pub leaves_unbound: bool,
}
impl Preview {
    fn new(
        key: Key,
        addr: &ActionAddr,
        b: &WorkspaceActionBundle,
        state: &UserKeymapState,
        l: UiLang,
    ) -> Self {
        let map = state.effective_keymap();
        let mut p = Self {
            key,
            messages: vec![],
            blocked: false,
            unreliable: false,
            steal: false,
            leaves_unbound: false,
        };
        let conflicts = match validate_binding_candidate(&b.registry, map, addr, key) {
            Ok(c) => c,
            Err(e) => {
                p.blocked = true;
                p.messages.push(
                    if e == BindingValidationError::TextInputBareChar {
                        l.tr(
                            "Text editor shortcuts require Ctrl or Alt",
                            "В редакторе нужно сочетание с Ctrl или Alt",
                        )
                    } else {
                        user_keymap::EditError::Validation(e).reason(l)
                    }
                    .into(),
                );
                return p;
            }
        };
        p.unreliable = matches!(
            check_terminal_deliverability(key, None),
            TerminalDeliverability::Unreliable { .. }
        );
        let mut shadows = vec![];
        for c in conflicts {
            let (name, scope) = b.label_en_ru(&c.incumbent, l);
            let ru = matches!(l, UiLang::Ru);
            match c.kind {
                ConflictKind::HardSameScope => {
                    p.steal = true;
                    p.messages.push(if ru {
                        format!("Уже занято: {name} ({scope})")
                    } else {
                        format!("Already used by {name} ({scope})")
                    });
                    if would_empty_protected(&b.registry, map, &c.incumbent, &[key]) {
                        p.blocked = true;
                        p.messages.push(lockout(&name, l));
                    } else if !b.is_rebindable(&c.incumbent) {
                        p.blocked = true;
                        p.messages.push(readonly(l).into());
                    }
                    p.leaves_unbound |= map.bindings_for(&c.incumbent).len() == 1;
                }
                ConflictKind::ShadowGlobalVsScreen { winner } => {
                    let winner = b.label_en_ru(&winner, l).0;
                    shadows.push(if ru {
                        format!("Перекрывается с «{name}» ({scope}) — сработает «{winner}»")
                    } else {
                        format!("Overlaps with {name} ({scope}) — {winner} takes precedence")
                    });
                }
            }
        }
        p.messages.extend(shadows);
        p
    }
}
fn lockout(name: &str, l: UiLang) -> String {
    if matches!(l, UiLang::Ru) {
        format!("Нельзя забрать: у «{name}» должна остаться клавиша")
    } else {
        format!("Cannot reassign: {name} must keep a key")
    }
}
fn readonly(l: UiLang) -> &'static str {
    l.tr(
        "Read-only shortcut: cannot be reassigned yet",
        "Сочетание только для чтения: пока нельзя переназначить",
    )
}

impl ShortcutsView {
    pub(in crate::commands::workspace_tui) fn editing(&self) -> bool {
        self.dialog.is_some()
    }
    fn command(&self, event: &Event) -> Option<Command> {
        use Command::*;
        match event {
            Event::Mouse(m) if m.kind == MouseEventKind::Down(MouseButton::Left) => {
                let point = (m.column, m.row).into();
                if self.table.contains(point) {
                    let row = self.offset + usize::from(m.row - self.table.y);
                    if self
                        .click
                        .is_some_and(|(i, t)| i == row && t.elapsed() < Duration::from_millis(450))
                    {
                        return Some(Replace);
                    }
                }
                self.buttons
                    .iter()
                    .find(|(r, _)| r.contains(point))
                    .map(|(_, cmd)| *cmd)
            }
            Event::Key(k) if k.kind == KeyEventKind::Press && !self.press => {
                match (k.code, k.modifiers) {
                    (K::Enter, M::NONE)
                        if self.host == ShortcutsHost::SettingsPage && !self.notice =>
                    {
                        Some(Replace)
                    }
                    (K::F(4), M::NONE) => Some(Replace),
                    (K::F(5), M::NONE) | (K::Char('r' | 'R'), M::ALT) => Some(Reset),
                    (K::F(6), M::NONE) | (K::Char('a' | 'A'), M::ALT) => Some(Add),
                    (K::F(7), M::NONE) | (K::Char('m' | 'M'), M::ALT) => Some(Modified),
                    (K::F(8), M::NONE) | (K::Char('u' | 'U'), M::ALT) => Some(Unbind),
                    (K::F(9), M::NONE) => Some(ResetAll),
                    _ => None,
                }
            }
            _ => None,
        }
    }
    pub(super) fn edit_input(
        &mut self,
        event: &Event,
        b: &WorkspaceActionBundle,
        state: &mut UserKeymapState,
        l: UiLang,
    ) -> Effect {
        use Command::*;
        use EditDialog::*;
        let result = if let Some(dialog) = &mut self.dialog {
            let Event::Key(k) = event else {
                return Effect::Stay;
            };
            if k.kind != KeyEventKind::Press {
                return Effect::Stay;
            }
            match (k.code, k.modifiers, dialog) {
                (K::Esc, M::NONE, _) | (K::Enter, M::NONE, Refusal(_)) => {
                    self.dialog = None;
                    return Effect::Stay;
                }
                (K::Enter, M::NONE, ConfirmReset) => state.reset_all(b),
                (
                    K::Enter,
                    M::NONE,
                    Capture {
                        replace,
                        preview: Some(p),
                    },
                ) if !p.blocked => {
                    let (key, steal, replace) = (p.key, p.steal, *replace);
                    let addr = &self.selected().unwrap().addr;
                    if replace {
                        state.replace_primary(b, addr, key, steal)
                    } else {
                        state.add_secondary(b, addr, key, steal)
                    }
                }
                (K::Enter, M::NONE, _) => return Effect::Stay,
                (
                    K::Char('p' | 'P'),
                    M::NONE,
                    Capture {
                        preview: Some(p), ..
                    },
                ) if p.unreliable => {
                    self.dialog = None;
                    return Effect::Probe;
                }
                (_, _, Capture { replace, .. }) => {
                    let replace = *replace;
                    let preview = captured(event)
                        .map(|key| Preview::new(key, &self.selected().unwrap().addr, b, state, l));
                    self.dialog = Some(Capture { replace, preview });
                    return Effect::Stay;
                }
                _ => return Effect::Stay,
            }
        } else {
            let Some(cmd) = self.command(event) else {
                return self.input(event);
            };
            self.click = None;
            if cmd == Modified {
                self.only_modified = !self.only_modified;
                self.filter();
                return Effect::Stay;
            }
            if cmd == ResetAll {
                self.dialog = Some(ConfirmReset);
                return Effect::Stay;
            }
            let Some(entry) = self.selected() else {
                return Effect::Stay;
            };
            let addr = &entry.addr;
            if !b.is_rebindable(addr) {
                self.dialog = Some(Refusal(
                    if b.is_two_key_chord(addr) {
                        l.tr(
                            "Multi-key chords are read-only",
                            "Многоклавишные аккорды только для чтения",
                        )
                    } else {
                        readonly(l)
                    }
                    .into(),
                ));
                return Effect::Stay;
            }
            match cmd {
                Reset if entry.modified => state.reset_one(b, addr),
                Unbind => {
                    if b.registry.get(addr).unwrap().policy()
                        == vibe_actions::BindingPolicy::Protected
                    {
                        self.dialog = Some(Refusal(lockout(&entry.name, l)));
                        return Effect::Stay;
                    }
                    state.unbind_all(b, addr)
                }
                Replace | Add => {
                    self.dialog = Some(Capture {
                        replace: cmd == Replace,
                        preview: None,
                    });
                    return Effect::Stay;
                }
                _ => return Effect::Stay,
            }
        };
        self.dialog = result.err().map(|err| Refusal(err.reason(l).into()));
        Effect::Stay
    }
}
fn captured(event: &Event) -> Option<Key> {
    if matches!(event,Event::Key(k) if k.modifiers.intersects(M::SUPER|M::META|M::HYPER)) {
        return None;
    }
    let mut key = keymap_bridge::event_to_key(event)?;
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

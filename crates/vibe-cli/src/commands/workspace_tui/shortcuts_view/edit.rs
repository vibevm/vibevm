#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::keymap_bridge;
use crate::commands::tree::tui::ui::{DangerModalState, DangerOutcome};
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
    ConfirmReset(String, DangerModalState),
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
                        p.messages.push(lockout(&key.to_string(), &name, l));
                    } else if !b.is_rebindable(&c.incumbent) {
                        p.blocked = true;
                        p.messages.push(readonly(l).into());
                    }
                    if !p.blocked {
                        let remaining = map
                            .bindings_for(&c.incumbent)
                            .iter()
                            .filter(|b| &b.chord[..] != [key])
                            .map(|b| format_chord(&b.chord))
                            .collect::<Vec<_>>()
                            .join("/");
                        if remaining.is_empty() {
                            p.leaves_unbound = true;
                        } else {
                            p.messages.push(if ru {
                                format!("у «{name}» останется {remaining}")
                            } else {
                                format!("«{name}» will keep {remaining}")
                            });
                        }
                    }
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
pub(super) fn lockout(key: &str, name: &str, l: UiLang) -> String {
    if matches!(l, UiLang::Ru) {
        format!(
            "Клавиша «{key}» — единственная клавиша действия «{name}». Сначала добавьте ему другую клавишу (F6)."
        )
    } else {
        format!(r#"Key "{key}" is the only shortcut for "{name}". Add another key first (F6)."#)
    }
}

pub(super) fn reset_message(n: usize, preserve: bool, l: UiLang) -> String {
    if n == 0 {
        return l
            .tr(
                "No modified shortcuts to reset.",
                "Изменённых сочетаний нет.",
            )
            .into();
    }
    if matches!(l, UiLang::Ru) {
        let plural = match (n % 100, n % 10) {
            (11..=14, _) => "изменённых сочетаний",
            (_, 1) => "изменённое сочетание",
            (_, 2..=4) => "изменённых сочетания",
            _ => "изменённых сочетаний",
        };
        let outcome = if preserve {
            "Ваши настройки сочетаний будут очищены."
        } else {
            "Ваши настройки сочетаний будут удалены."
        };
        format!("Сбросить {n} {plural} к стандартным? {outcome}")
    } else {
        let noun = if n == 1 { "shortcut" } else { "shortcuts" };
        let outcome = if preserve {
            "Your shortcut overrides will be cleared."
        } else {
            "Your shortcut overrides will be deleted."
        };
        format!("Reset {n} modified {noun} to defaults? {outcome}")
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
    pub(in crate::commands::workspace_tui) fn reset_open(&self) -> bool {
        matches!(self.dialog, Some(EditDialog::ConfirmReset(..)))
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
            if let ConfirmReset(_, focus) = dialog {
                match focus.handle_key(*k) {
                    DangerOutcome::Cancelled => {
                        self.dialog = None;
                        return Effect::Stay;
                    }
                    DangerOutcome::Pending => return Effect::Stay,
                    DangerOutcome::Confirmed => {}
                }
            }
            match (k.code, k.modifiers, dialog) {
                (K::Esc, M::NONE, _) | (K::Enter, M::NONE, Refusal(_)) => {
                    self.dialog = None;
                    return Effect::Stay;
                }
                (K::Enter, M::NONE, ConfirmReset(..)) => state.reset_all(b),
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
                let n = self.entries.iter().filter(|e| e.modified).count();
                // The loader preserves exactly the diagnostics with a named entry.
                let preserve = state.issues().iter().any(|issue| issue.entry.is_some());
                let msg = reset_message(n, preserve, l);
                self.dialog = Some(if n == 0 {
                    Refusal(msg)
                } else {
                    ConfirmReset(msg, DangerModalState::new())
                });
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
                        self.dialog = Some(Refusal(if entry.bindings.len() == 1 {
                            lockout(&entry.keys, &entry.name, l)
                        } else {
                            l.tr(
                                "Cannot remove all shortcuts: this action must keep a key",
                                "Нельзя убрать все сочетания: у действия должна остаться клавиша",
                            )
                            .into()
                        }));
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

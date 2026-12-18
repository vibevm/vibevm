#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::keymap_bridge;
pub(super) fn ambiguous(key: &str) -> bool {
    matches!(
        key.to_ascii_lowercase().as_str(),
        "ctrl+i"
            | "ctrl+h"
            | "ctrl+enter"
            | "ctrl+space"
            | "ctrl+shift+k"
            | "ctrl+shift+z"
            | "ctrl+shift+p"
            | "alt+["
            | "ctrl+-"
            | "ctrl+="
            | "ctrl++"
            | "ctrl+\\"
            | "double shift"
            | "doubleshift"
            | "shift+1"
            | "shift+2"
            | "shift+3"
            | "alt+<"
            | "alt+>"
            | "shift+delete"
            | "˚"
    )
}
impl ShortcutsView {
    fn toggle(&mut self) {
        self.press = !self.press;
        self.query.clear();
        self.filter();
    }
    pub(super) fn input(&mut self, event: &Event) -> Effect {
        let modal = self.host == ShortcutsHost::HelpModal;
        match event {
            Event::Mouse(m) => {
                let point = (m.column, m.row).into();
                match m.kind {
                    MouseEventKind::ScrollUp => self.step(-3),
                    MouseEventKind::ScrollDown => self.step(3),
                    MouseEventKind::Down(MouseButton::Left) => {
                        if self.toggle.contains(point) {
                            self.toggle();
                        } else if self.probe.contains(point) && self.notice {
                            return Effect::Probe;
                        } else if self.search.contains(point) && modal {
                            return Effect::Search;
                        } else if self.table.contains(point) {
                            let row = self.offset + usize::from(m.row - self.table.y);
                            if matches!(self.rows.get(row), Some(Row::Item(_))) {
                                self.selected = row;
                                if modal
                                    && !self.press
                                    && self.click.is_some_and(|(i, t)| {
                                        i == row && t.elapsed() < Duration::from_millis(450)
                                    })
                                {
                                    self.click = None;
                                    return Effect::Run;
                                }
                                self.click = Some((row, Instant::now()));
                            }
                        }
                    }
                    _ => {}
                }
            }
            Event::Paste(text) if !self.press => {
                self.query
                    .extend(text.chars().filter(|c| !c.is_control()).take(256));
                self.filter();
            }
            Event::Key(k) if k.kind == KeyEventKind::Press => match (k.code, k.modifiers) {
                (K::Tab, M::NONE) | (K::Char('k' | 'K'), M::ALT) => self.toggle(),
                (K::Esc, _) if self.press => self.toggle(),
                (K::Esc, _) => return Effect::Close,
                (K::Enter, M::NONE) if self.notice => return Effect::Probe,
                _ if self.press => {
                    self.query = keymap_bridge::event_to_key(event)
                        .map(|mut key| {
                            if let vibe_actions::KeyCode::Char(c) = key.code {
                                if key.mods.contains(vibe_actions::KeyModifiers::SHIFT) {
                                    key.code = vibe_actions::KeyCode::Char(c.to_ascii_uppercase());
                                } else if key.mods != vibe_actions::KeyModifiers::NONE {
                                    key.code = vibe_actions::KeyCode::Char(c.to_ascii_lowercase());
                                }
                            }
                            key.to_string()
                        })
                        .unwrap_or_default();
                    self.filter();
                    self.notice |= self.rows.is_empty();
                }
                (K::F(1), _) if modal => return Effect::Search,
                (K::Enter, M::NONE) if modal => return Effect::Run,
                (K::Up, _) => self.step(-1),
                (K::Down, _) => self.step(1),
                (K::PageDown, _) => self.step(self.table.height as isize),
                (K::PageUp, _) => self.step(-(self.table.height as isize)),
                (K::Backspace, _) => {
                    self.query.pop();
                    self.filter();
                }
                (K::Char('u'), M::CONTROL) => {
                    self.query.clear();
                    self.filter();
                }
                (K::Char(c), mods) if (mods.is_empty() || mods == M::SHIFT) && !c.is_control() => {
                    self.query.push(c);
                    self.filter();
                }
                _ => {}
            },
            _ => {}
        }
        Effect::Stay
    }
}

#![deny(unsafe_code)]
use super::super::agents_pult::Pult;
use super::{Intent, Preview};
use ratatui_crossterm::crossterm::event::{
    Event, KeyCode as K, KeyEventKind, KeyModifiers as M, MouseButton, MouseEventKind,
};
use vibe_agents::transfer::{Fragment, Provenance};
impl Pult {
    pub(in super::super) fn browser_active(&self) -> bool {
        self.stage
            .link
            .as_ref()
            .is_some_and(|h| h.label == "browser:tab")
            && self.stage.page.is_none()
            && self.stage.message.is_none()
            && self.stage.dialog.is_none()
            && !self.stage.unc
    }
    pub(in super::super) fn browser_event(&mut self, event: &Event) -> bool {
        let v = &mut self.browser;
        let key = match event {
            Event::Mouse(m) => {
                match m.kind {
                    MouseEventKind::Down(MouseButton::Left) => v.click(m.column, m.row),
                    MouseEventKind::ScrollUp => v.window.scroll = v.window.scroll.saturating_sub(3),
                    MouseEventKind::ScrollDown if !v.window.hits.is_empty() => {
                        v.window.scroll = (v.window.scroll + 3).min(v.window.max_scroll)
                    }
                    _ => (),
                }
                return true;
            }
            Event::Key(k) if k.kind == KeyEventKind::Press => {
                let shift = k.modifiers.contains(M::SHIFT);
                let ctrl = k.modifiers.contains(M::CONTROL);
                match k.code {
                    K::Esc if !v.window.editing => {
                        self.stage.link = None;
                        self.browser = Preview::default();
                        return true;
                    }
                    K::Esc => "Esc".into(),
                    K::Home if !v.window.editing || k.modifiers.contains(M::ALT) => "Home".into(),
                    K::Enter if shift && v.window.editing => "Shift+Enter".into(),
                    K::Enter => "Enter".into(),
                    K::Up => "Up".into(),
                    K::Down => "Down".into(),
                    K::Backspace => if shift {
                        "Shift+Backspace"
                    } else {
                        "Backspace"
                    }
                    .into(),
                    K::Tab | K::BackTab if ctrl => if shift || k.code == K::BackTab {
                        "Ctrl+Shift+Tab"
                    } else {
                        "Ctrl+Tab"
                    }
                    .into(),
                    K::F(12) if shift => "Shift+F12".into(),
                    K::F(n) => format!("F{n}"),
                    K::Char(c) if ctrl => format!("Ctrl+{}", c.to_ascii_uppercase()),
                    K::Char(c) if v.window.editing => c.to_string(),
                    K::Char(c) => c.to_uppercase().collect(),
                    _ => return true,
                }
            }
            Event::Key(_) | Event::Paste(_) => return true,
            _ => return false,
        };
        let intent = v.key(&key);
        if let Some(text) = v.window.picked.clone() {
            match intent {
                Some(Intent::Pocket) => {
                    let _ = self.stage.pocket.capture(Fragment::output(
                        &text,
                        None,
                        Provenance {
                            captured_at_ms: self.now_ms,
                            ..Default::default()
                        },
                    ));
                }
                Some(Intent::Quote) => {
                    self.stage.link = None;
                    self.stage.compose(Some((
                        if self.stage.ru {
                            "Браузер"
                        } else {
                            "Browser"
                        }
                        .into(),
                        text,
                    )));
                    if let Some(name) = &v.window.driver
                        && let Some(id) = self
                            .stage
                            .sessions
                            .keys()
                            .find(|id| self.stage.title(id) == name)
                    {
                        let target = self.stage.target(id);
                        if let Some(message) = &mut self.stage.message {
                            message.recipient = Some(target);
                        }
                    }
                    self.browser = Preview::default();
                }
                _ => (),
            }
        }
        true
    }
}

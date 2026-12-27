#![deny(unsafe_code)]
use super::super::agents_pult::Pult;
use super::{Intent, Preview};
use ratatui_crossterm::crossterm::event::{
    Event, KeyCode as K, KeyEventKind, KeyModifiers as M, MouseButton, MouseEventKind,
};
use vibe_agents::transfer::{Fragment, Provenance};
impl Pult {
    pub(in super::super) fn bind_browser(&mut self) {
        if !self.browser.bound()
            && let Some(view) = self
                .stage
                .link
                .as_ref()
                .and_then(|h| self.stage.session_preview(h))
        {
            self.browser = view;
        }
    }
    pub(in super::super) fn browser_active(&self) -> bool {
        self.stage
            .link
            .as_ref()
            .is_some_and(|h| matches!(h.label.as_str(), "browser:tab" | "browser:split"))
            && self.stage.page.is_none()
            && self.stage.message.is_none()
            && self.stage.dialog.is_none()
            && !self.stage.unc
    }
    pub(in super::super) fn browser_event(&mut self, event: &Event) -> bool {
        self.mapped_browser_event(event, &vibe_actions::Keymap::new())
    }
    pub(in super::super) fn mapped_browser_event(
        &mut self,
        event: &Event,
        km: &vibe_actions::Keymap,
    ) -> bool {
        use crate::commands::tree::tui::keymap_bridge::event_to_key;
        self.bind_browser();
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
                let mapped = event_to_key(event)
                    .and_then(|key| {
                        km.scoped_stroke(key, "vibe.agents", |name| shortcut(name).is_some())
                    })
                    .and_then(|a| shortcut(a.name()));
                if k.code == K::Esc || mapped == Some("Close") {
                    if v.escape() {
                        return true;
                    }
                    self.stage.link = None;
                    self.browser = Preview::default();
                    return true;
                }
                if let Some(key) = mapped.filter(|_| !v.shortcut_captured()) {
                    key.to_owned()
                } else {
                    match k.code {
                        K::Left if k.modifiers.contains(M::ALT) => "Backspace".into(),
                        K::Right if k.modifiers.contains(M::ALT) => "Shift+Backspace".into(),
                        K::PageUp => "PgUp".into(),
                        K::PageDown => "PgDn".into(),
                        K::End => "End".into(),
                        K::Char(c) if ctrl && shift && c.eq_ignore_ascii_case(&'g') => {
                            "Ctrl+Shift+G".into()
                        }
                        K::F(3) if shift => "Shift+F3".into(),
                        K::Home if !v.window.editing || k.modifiers.contains(M::ALT) => {
                            "Home".into()
                        }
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

fn shortcut(name: &str) -> Option<&'static str> {
    Some(match name {
        "browser.find" => "Ctrl+F",
        "browser.back" => "Backspace",
        "browser.forward" => "Shift+Backspace",
        "browser.reload" => "Ctrl+R",
        "tabs.close" => "Close",
        _ => return None,
    })
}

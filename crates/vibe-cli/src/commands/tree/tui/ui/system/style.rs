#![deny(unsafe_code)]
use super::super::Role;
use super::{Modifier, Style, Theme, Tier};

pub(crate) struct SystemStyle<'a>(pub &'a Theme);
impl SystemStyle<'_> {
    pub fn tier(&self) -> Tier {
        self.0.tier()
    }
    pub fn mono(&self) -> bool {
        self.tier() == Tier::T0
    }
    pub fn base(&self) -> Style {
        self.0.panel()
    }
    pub fn text(&self) -> Style {
        self.0.text()
    }
    pub fn muted(&self) -> Style {
        self.0.dim()
    }
    pub fn subtle(&self) -> Style {
        Style::new().fg(self.0.color(Role::Subtext))
    }
    pub fn heading(&self) -> Style {
        self.text().add_modifier(Modifier::BOLD)
    }
    pub fn panel_title(&self, focused: bool) -> Style {
        if focused {
            self.heading()
        } else {
            self.muted()
        }
    }
    pub fn panel_border(&self, focused: bool) -> Style {
        if focused {
            self.0.accent()
        } else {
            self.0.border()
        }
    }
    pub fn modal_border(&self, danger: bool) -> Style {
        if danger {
            self.0.danger_border()
        } else {
            self.0.border()
        }
    }
    pub fn modal_title(&self, danger: bool) -> Style {
        if danger {
            let badge = self.0.danger_badge();
            if self.mono() {
                badge.add_modifier(Modifier::REVERSED)
            } else {
                badge
            }
        } else {
            self.0.modal_surface().patch(self.heading())
        }
    }
    pub fn active(&self) -> Style {
        super::super::active_selection(self.0).add_modifier(Modifier::BOLD)
    }
    pub fn inactive(&self) -> Style {
        self.subtle().bg(self.0.color(Role::Surface1))
    }
    pub fn column_header(&self) -> Style {
        self.muted()
    }
    pub fn button_focused(&self) -> Style {
        self.active()
    }
    pub fn warning(&self) -> Style {
        self.0.warning()
    }
    pub fn danger(&self) -> Style {
        self.0.danger()
    }
    pub fn success(&self) -> Style {
        self.0.success()
    }
}

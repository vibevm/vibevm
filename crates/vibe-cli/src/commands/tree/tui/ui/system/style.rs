#![deny(unsafe_code)]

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
        self.0.context_muted()
    }
    pub fn subtle(&self) -> Style {
        self.0.context_primary()
    }
    pub fn heading(&self) -> Style {
        self.text().add_modifier(Modifier::BOLD)
    }
    pub fn panel_title(&self, focused: bool) -> Style {
        self.0.panel_title(focused)
    }
    pub fn panel_border(&self, focused: bool) -> Style {
        self.0.panel_border(focused)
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
        self.0.cursor_active()
    }
    pub fn inactive(&self) -> Style {
        self.0.cursor_inactive()
    }
    pub fn column_header(&self) -> Style {
        self.0.column_header()
    }
    pub fn button_focused(&self) -> Style {
        self.0.button_focused()
    }
    pub fn warning(&self) -> Style {
        self.0.status_warn()
    }
    pub fn danger(&self) -> Style {
        self.0.status_danger()
    }
    pub fn success(&self) -> Style {
        self.0.status_ok()
    }
}

#![deny(unsafe_code)]
use super::*;

/// The sole adapter between diff layers and theme roles.
pub(super) struct DiffPalette<'a>(pub &'a Theme);
impl DiffPalette<'_> {
    pub fn mono(&self) -> bool {
        self.0.tier() == Tier::T0
    }
    pub fn sign(&self, kind: DiffKind) -> Style {
        match kind {
            DiffKind::Removed => self.0.danger(),
            DiffKind::Added => self.0.success(),
            DiffKind::Context => self.0.surface_muted(),
            _ => self.0.text(),
        }
    }
    pub fn line(&self, kind: DiffKind) -> Style {
        let mut s = self.0.text();
        if self.0.tier() >= Tier::T2 && kind != DiffKind::Context {
            s.bg = self.0.modal_surface().bg;
        }
        s
    }
    pub fn word(&self, old: bool) -> Style {
        let mut s = Style::new();
        if self.0.tier() >= Tier::T2 {
            s.bg = self.0.header().bg;
        }
        if self.mono() {
            s.add_modifier(if old {
                Modifier::UNDERLINED
            } else {
                Modifier::BOLD
            })
        } else {
            s.add_modifier(
                Modifier::BOLD
                    | if old {
                        Modifier::CROSSED_OUT
                    } else {
                        Modifier::UNDERLINED
                    },
            )
        }
    }
    pub fn syntax_style(&self, tok: SyntaxToken) -> Style {
        let mut s = self.0.syntax_style(tok);
        s.bg = None;
        s
    }
    pub fn header(&self) -> Style {
        self.0.header()
    }
    pub fn fold(&self) -> Style {
        self.0.surface_muted()
    }
}

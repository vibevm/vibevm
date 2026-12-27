#![deny(unsafe_code)]
use super::{Color, Modifier, Rgb, Role, Style, Theme, Tier};

// Composition aliases preserve the fixed palette contract. Resolve these through
// role_fg/section_badge: enabled sections use the palette's green diff ink.
#[allow(non_upper_case_globals)]
impl Role {
    pub const Danger: Self = Self::Love;
    pub const Success: Self = Self::ButtonOn;
    pub const Info: Self = Self::Foam;
    pub const Warning: Self = Self::Gold;
}

impl Theme {
    pub fn base(&self) -> Style {
        self.panel()
    }
    fn section_color(&self, role: Role) -> Color {
        match role {
            Role::Success => self.diff_added_sign().fg.unwrap_or(self.color(Role::Foam)),
            Role::Accent => self.color(Role::Iris),
            _ => self.color(role),
        }
    }
    pub fn role_fg(&self, role: Role) -> Style {
        Style::new().fg(self.section_color(role))
    }
    pub fn role_fg_bold(&self, role: Role) -> Style {
        self.role_fg(role).add_modifier(Modifier::BOLD)
    }
    pub fn section_tint(&self, role: Role) -> Style {
        match self.section_color(role) {
            Color::Rgb(r, g, b) => {
                let Rgb(x, y, z) = self.role_rgb(Role::Base);
                let mix = |a: u8, b: u8| ((82 * u16::from(a) + 18 * u16::from(b)) / 100) as u8;
                self.text().bg(Color::Rgb(mix(x, r), mix(y, g), mix(z, b)))
            }
            _ if self.tier() == Tier::T0 => Style::default(),
            _ => self.surface(),
        }
    }
    pub fn hint_bg(&self, picked: bool) -> Style {
        if self.tier() == Tier::T0 {
            return Style::default();
        }
        let role = if picked { Role::Success } else { Role::Iris };
        match self.section_color(role) {
            Color::Rgb(r, g, b) => {
                let Rgb(x, y, z) = self.role_rgb(Role::Base);
                let weight = if picked { 28 } else { 22 };
                let mix = |a: u8, b: u8| {
                    (((100 - weight) * u16::from(a) + weight * u16::from(b)) / 100) as u8
                };
                Style::default().bg(Color::Rgb(mix(x, r), mix(y, g), mix(z, b)))
            }
            _ => self.section_tint(role),
        }
    }
    pub fn section_badge(&self, role: Role) -> Style {
        let style = if self.tier() == Tier::T0 {
            Style::new()
        } else {
            self.contrasting_fill(self.section_color(role), self.role_rgb(role), false)
        };
        style.add_modifier(Modifier::BOLD)
    }
    pub fn surface_band(&self) -> Style {
        self.surface()
    }
    pub fn surface_raised(&self) -> Style {
        self.text().bg(self.color(Role::Surface1))
    }
    pub fn danger_button(&self, focused: bool) -> Style {
        let style = self
            .role_fg_bold(Role::Text)
            .bg(self.section_color(Role::Danger));
        if focused {
            style.add_modifier(Modifier::UNDERLINED)
        } else {
            style
        }
    }
    pub fn cancel_button(&self, focused: bool) -> Style {
        if focused {
            self.section_badge(Role::Text)
        } else {
            self.surface_raised()
        }
    }
    pub fn code_added_bg(&self) -> Style {
        self.text().bg(self.diff_added_bg())
    }
    pub fn settings_accent(&self) -> Style {
        self.role_fg(Role::Rose)
    }
    pub fn settings_pill(&self) -> Style {
        self.section_badge(Role::Rose)
    }
    pub fn agents_tab(&self, active: bool) -> Style {
        if active {
            self.section_badge(Role::Iris)
        } else {
            self.role_fg(Role::Iris)
        }
    }
    pub(crate) fn popup_shadow(&self) -> Style {
        let Rgb(r, g, b) = self.role_rgb(Role::Base);
        Style::new().bg(Color::Rgb(r / 3, g / 3, b / 3))
    }
}

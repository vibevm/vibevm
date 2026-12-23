#![deny(unsafe_code)]
//! Semantic foregrounds pair sRGB with an explicit, contrast-checked xterm index.

use super::{Color, Modifier, PaletteName, Rgb, Role, Style, Theme, Tier};

#[derive(Clone, Copy)]
pub(super) struct Ink(pub(super) u32, pub(super) u8);

struct Inks {
    danger: Ink,
    block3: Ink,
    subtle: Ink,
    border: Ink,
    muted: Ink,
}

impl PaletteName {
    #[rustfmt::skip]
    fn inks(self) -> Inks {
        use PaletteName::*;
        let [danger, block3, subtle, border, muted] = match self {
            MisanthropicDark =>  [Ink(0xf0607a,204), Ink(0x93acd0,110), Ink(0xc2beb2,250), Ink(0x6b685f,241), Ink(0x949086,246)],
            MisanthropicLight => [Ink(0xab144e,89),  Ink(0x465999,60),  Ink(0x5e5d59,59),  Ink(0x87857e,244), Ink(0x6a6861,241)],
            RosePine =>          [Ink(0xf67370,203), Ink(0x6aaff6,75),  Ink(0x908caa,247), Ink(0x6e6a86,60),  Ink(0x8a86a2,246)],
            Mocha =>             [Ink(0xff8984,217), Ink(0x74b4fa,111), Ink(0xb7bcdd,152), Ink(0x6c7086,243), Ink(0xa5a9bf,249)],
            Macchiato =>         [Ink(0xff9992,217), Ink(0x78baff,111), Ink(0xbbc0db,152), Ink(0x6e738d,243), Ink(0xaeb3cd,251)],
            Frappe =>            [Ink(0xffaca3,223), Ink(0x82c4ff,117), Ink(0xcad0ea,253), Ink(0x737994,244), Ink(0xbbc1dc,152)],
            Latte =>             [Ink(0xa20a32,88),  Ink(0x1b5697,24),  Ink(0x464b63,239), Ink(0x9ca0b0,248), Ink(0x4f5363,239)],
            Midnight =>          [Ink(0xff93a1,224), Ink(0xb2b4ff,147), Ink(0xc8e1ff,189), Ink(0x8cb8e6,110), Ink(0x8cb8e6,152)],
        };
        Inks { danger, block3, subtle, border, muted }
    }
}

impl Theme {
    pub(super) fn ink(&self, Ink(hex, index): Ink, ansi: Color) -> Color {
        match self.tier {
            Tier::T3 => {
                let Rgb(r, g, b) = Rgb::hex(hex);
                Color::Rgb(r, g, b)
            }
            Tier::T2 => Color::Indexed(index),
            Tier::T1 => ansi,
            Tier::T0 => Color::Reset,
        }
    }

    pub(super) fn danger_rgb(&self) -> Rgb {
        Rgb::hex(self.name.inks().danger.0)
    }
    pub(super) fn danger_color(&self) -> Color {
        self.ink(self.name.inks().danger, Color::Red)
    }

    pub(crate) fn panel_border(&self, focused: bool) -> Style {
        if focused {
            self.accent()
        } else {
            Style::new().fg(self.ink(self.name.inks().border, Color::DarkGray))
        }
    }
    pub(crate) fn panel_title(&self, focused: bool) -> Style {
        if focused {
            self.text().add_modifier(Modifier::BOLD)
        } else {
            self.muted_text()
        }
    }
    pub(crate) fn panel_body(&self, focused: bool) -> Style {
        if focused {
            self.text()
        } else {
            self.inactive_text()
        }
    }
    pub(crate) fn cursor_active(&self) -> Style {
        let style = self.badge(Role::Accent).add_modifier(Modifier::BOLD);
        if self.tier == Tier::T1 {
            style.add_modifier(Modifier::UNDERLINED)
        } else {
            style
        }
    }
    pub(crate) fn cursor_inactive(&self) -> Style {
        let style = self.inactive_text().bg(self.inactive_cursor_bg());
        if self.tier == Tier::T1 {
            style.add_modifier(Modifier::UNDERLINED)
        } else {
            style
        }
    }
    pub(crate) fn tab_block(&self, block: u8, active: bool) -> Style {
        if active {
            return self.cursor_active();
        }
        match block {
            1 => Style::new().fg(self.color(Role::Iris)),
            4 => self.status_warn(),
            2 => self.status_ok(),
            3 => self.block3_tab(),
            _ => self.settings_tab(),
        }
    }
    pub(crate) fn button_focused(&self) -> Style {
        self.cursor_active()
    }
    pub(crate) fn button_default(&self) -> Style {
        self.text()
    }
    pub(crate) fn button_danger(&self, focused: bool) -> Style {
        if focused {
            self.button_focused()
        } else {
            self.danger()
        }
    }
    pub(crate) fn button_disabled(&self) -> Style {
        self.muted_text()
    }
    pub(crate) fn column_header(&self) -> Style {
        self.muted_text()
    }
    pub(crate) fn key_label(&self) -> Style {
        self.muted_text()
    }
    pub(crate) fn hint_bar(&self, modal: bool) -> Style {
        if modal {
            self.context_primary()
        } else {
            self.muted_text()
        }
    }
    pub(crate) fn context_primary(&self) -> Style {
        Style::new().fg(self.ink(self.name.inks().subtle, Color::Gray))
    }
    pub(crate) fn context_muted(&self) -> Style {
        self.muted_text()
    }
    pub(crate) fn status_ok(&self) -> Style {
        Style::new().fg(self.color(Role::Foam))
    }
    pub(crate) fn status_warn(&self) -> Style {
        self.warning()
    }
    pub(crate) fn status_danger(&self) -> Style {
        self.danger()
    }
    pub(crate) fn status_info(&self) -> Style {
        self.context_primary()
    }
    pub(crate) fn block3_tab(&self) -> Style {
        Style::new().fg(self.ink(
            self.name.inks().block3,
            if self.is_light() {
                Color::Blue
            } else {
                Color::LightBlue
            },
        ))
    }
    /// Git references convey location, not warning or action status.
    pub(crate) fn ref_badge(&self) -> Style {
        if self.tier == Tier::T0 {
            Style::new()
        } else {
            self.block3_tab()
        }
    }
    pub(crate) fn settings_tab(&self) -> Style {
        self.context_primary()
    }
    pub(crate) fn inactive_cursor_bg(&self) -> Color {
        self.color(Role::Surface1)
    }
    pub(crate) fn inactive_text(&self) -> Style {
        self.context_primary()
    }
    pub(crate) fn muted_text(&self) -> Style {
        Style::new().fg(self.ink(self.name.inks().muted, Color::DarkGray))
    }
}

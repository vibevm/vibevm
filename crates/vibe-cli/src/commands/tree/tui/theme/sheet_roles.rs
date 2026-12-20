#![deny(unsafe_code)]
//! Sheet and ribbon surfaces. ANSI and mono leave the terminal background alone.

use super::roles::Ink;
use super::{Color, Modifier, PaletteName, Role, Style, Theme, Tier, contrast, projected_rgb};
use super::{SyntaxTheme, SyntaxToken};

struct SheetInks {
    page: Ink,
    canvas: Ink,
    band: Ink,
    body: Ink,
    marker: Ink,
}

impl PaletteName {
    #[rustfmt::skip]
    fn sheet_inks(self) -> SheetInks {
        use PaletteName::*;
        // Independent indices keep the page distinct and marks legible after projection.
        let [page, canvas, band, body, marker] = match self {
            MisanthropicDark =>  [Ink(0x141413, 233), Ink(0x2a2824, 235), Ink(0x22211e, 234), Ink(0x32302b, 236), Ink(0x949086, 245)],
            MisanthropicLight => [Ink(0xfaf9f5, 231), Ink(0xd8d6d1, 188), Ink(0xe5e2d7, 254), Ink(0xf0eee6, 255), Ink(0x87857e, 244)],
            RosePine =>          [Ink(0x191724, 234), Ink(0x312e3f, 236), Ink(0x1f1d2e, 235), Ink(0x26233a, 236), Ink(0x6e6a86, 243)],
            Mocha =>             [Ink(0x1e1e2e, 235), Ink(0x3b3c4f, 238), Ink(0x313244, 237), Ink(0x45475a, 239), Ink(0x6c7086, 243)],
            Macchiato =>         [Ink(0x24273a, 236), Ink(0x40445a, 239), Ink(0x363a4f, 238), Ink(0x494d64, 240), Ink(0x6e738d, 244)],
            Frappe =>            [Ink(0x303446, 237), Ink(0x494e63, 240), Ink(0x414559, 239), Ink(0x51576d, 59),  Ink(0x787e9a, 102)],
            Latte =>             [Ink(0xeff1f5, 255), Ink(0xc4c8d3, 251), Ink(0xccd0da, 252), Ink(0xdee0e8, 254), Ink(0x868a9d, 244)],
            Midnight =>          [Ink(0x000087, 18),  Ink(0x000058, 17),  Ink(0x102a6c, 17),  Ink(0x1e3f8a, 24),  Ink(0x8cb8e6, 110)],
        };
        SheetInks { page, canvas, band, body, marker }
    }
}

impl Theme {
    fn sheet_surface(&self, ink: Ink) -> Style {
        if self.tier < Tier::T2 {
            Style::new()
        } else {
            Style::new().bg(self.ink(ink, Color::Reset))
        }
    }

    pub(crate) fn page(&self) -> Style {
        self.sheet_surface(self.name.sheet_inks().page)
    }

    pub(crate) fn canvas(&self) -> Style {
        self.sheet_surface(self.name.sheet_inks().canvas)
    }

    pub(crate) fn ribbon_band(&self) -> Style {
        self.sheet_surface(self.name.sheet_inks().band)
    }

    pub(crate) fn ribbon_body(&self) -> Style {
        self.sheet_surface(self.name.sheet_inks().body)
    }

    pub(crate) fn subdued_page_text(&self, ink: Style) -> Style {
        use ratatui_core::style::Stylize;
        ink.dim()
    }
    pub(crate) fn page_mark(&self) -> Style {
        if self.tier == Tier::T0 {
            return Style::new().add_modifier(Modifier::REVERSED);
        }
        Style::new().fg(self.ink(self.name.sheet_inks().marker, self.color(Role::Muted)))
    }

    pub(crate) fn editor_text_fg(&self) -> Color {
        match (self.name, self.tier) {
            (PaletteName::Latte, Tier::T2) => Color::Indexed(238),
            _ => self.color(Role::Text),
        }
    }

    pub(crate) fn editor_text_on(&self, surface: Style) -> Style {
        if self.tier == Tier::T0 {
            surface
        } else {
            surface.fg(self.editor_text_fg())
        }
    }

    pub(crate) fn chrome_subtext_on(&self, surface: Style) -> Style {
        let muted = self.color(Role::Subtext);
        match (projected_rgb(muted), surface.bg.and_then(projected_rgb)) {
            (Some(fg), Some(bg)) if contrast(fg, bg) >= 4.5 => surface.fg(muted),
            _ if self.tier == Tier::T1 => surface.fg(muted),
            _ => self.editor_text_on(surface),
        }
    }

    pub(crate) fn chrome_muted_on(&self, surface: Style) -> Style {
        self.chrome_subtext_on(surface)
    }

    pub(crate) fn ribbon_group_label_style(&self) -> Style {
        self.chrome_muted_on(self.ribbon_body())
    }

    pub(crate) fn canvas_secondary_style(&self) -> Style {
        self.chrome_muted_on(self.canvas())
    }

    /// Syntax normally targets Surface0. On indexed Midnight the page is
    /// brighter; borrow the cached, tint-safe projection for misses only.
    pub(crate) fn page_syntax_style(&self, token: SyntaxToken) -> Style {
        let style = self.syntax_style(token);
        if self.tier == Tier::T2 && self.name == PaletteName::Midnight {
            let floor = if self.syntax_theme == SyntaxTheme::Calm(self.name) {
                3.
            } else if token == SyntaxToken::Comment {
                3.6
            } else {
                4.5
            };
            let fg = style.fg.and_then(projected_rgb).expect("indexed syntax");
            let bg = self
                .page()
                .bg
                .and_then(projected_rgb)
                .expect("indexed page");
            if contrast(fg, bg) < floor {
                return self.diff_syntax_style(token);
            }
        }
        style
    }

    pub(crate) fn warning_ink(&self) -> Color {
        // Alert 94 falls below 5.84 on both indexed light pages.
        if self.tier == Tier::T2 && self.is_light() {
            // Even dark yellow 58 reaches only 5.79 on Latte; use bold text there.
            return if self.name == PaletteName::Latte {
                self.editor_text_fg()
            } else {
                Color::Indexed(58)
            };
        }
        self.diff_conflict_sign().fg.expect("conflict sign ink")
    }

    pub(crate) fn bidi_warning_style(&self) -> Style {
        if self.tier == Tier::T0 {
            Style::new().add_modifier(Modifier::REVERSED)
        } else {
            Style::new()
                .fg(self.warning_ink())
                .add_modifier(Modifier::BOLD)
        }
    }

    pub(crate) fn trailing_space_style(&self) -> Style {
        match self.tier {
            Tier::T3 | Tier::T2 => Style::new()
                .bg(self.diff_conflict_bg())
                .fg(self.warning_ink()),
            Tier::T1 => Style::new()
                .fg(self.warning_ink())
                .add_modifier(Modifier::UNDERLINED),
            Tier::T0 => Style::new().add_modifier(Modifier::REVERSED),
        }
    }

    pub(crate) fn ribbon_active_tab_style(&self) -> Style {
        match self.tier {
            Tier::T3 | Tier::T2 => self
                .editor_text_on(self.ribbon_body())
                .add_modifier(Modifier::BOLD),
            Tier::T1 => Style::new().add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
            Tier::T0 => Style::new().add_modifier(Modifier::BOLD),
        }
    }

    pub(crate) fn ribbon_toggled_style(&self) -> Style {
        if self.tier >= Tier::T2 {
            self.editor_text_on(self.page())
                .add_modifier(Modifier::BOLD)
        } else {
            self.ribbon_active_tab_style()
        }
    }

    pub(crate) fn ribbon_focused_style(&self) -> Style {
        match self.tier {
            Tier::T3 | Tier::T2 => self.cursor_active(),
            Tier::T1 => Style::new()
                .fg(self.color(Role::Accent))
                .add_modifier(Modifier::UNDERLINED),
            Tier::T0 => Style::new().add_modifier(Modifier::REVERSED),
        }
    }

    /// Invert only the KeyTip, never its adjacent button icon.
    pub(crate) fn key_label_style(&self) -> Style {
        self.editor_text_on(self.ribbon_body())
            .add_modifier(Modifier::REVERSED)
    }

    /// A marker-coloured chip against Page, without terminal dimming.
    pub(crate) fn key_label_muted_style(&self) -> Style {
        if self.tier < Tier::T2 {
            return self.ribbon_body();
        }
        let mut chip = Style::new();
        chip.fg = self.page().bg;
        chip.bg = self.page_mark().fg;
        chip
    }
}

#[cfg(test)]
#[test]
fn muted_keytips_use_marker_contrast() {
    use PaletteName::*;
    for name in [
        MisanthropicDark,
        MisanthropicLight,
        RosePine,
        Mocha,
        Macchiato,
        Frappe,
        Latte,
        Midnight,
    ] {
        for tier in [Tier::T2, Tier::T3] {
            let theme = Theme::new(name, tier);
            let chip = theme.key_label_muted_style();
            assert!(
                !chip
                    .add_modifier
                    .intersects(Modifier::DIM | Modifier::REVERSED)
            );
            let fg = chip.fg.and_then(projected_rgb).unwrap();
            let bg = chip.bg.and_then(projected_rgb).unwrap();
            assert!(contrast(fg, bg) >= 3.0, "{name:?} {tier:?}");
        }
    }
}

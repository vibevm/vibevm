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

impl PaletteName {
    // changelist.1..6: amber, violet, cyan, green, blue and red. The last
    // three also supply the semantic inks when staging replaces lists.
    #[rustfmt::skip]
    fn change_inks(self) -> [Ink; 6] {
        use PaletteName::*;
        match self {
            MisanthropicDark =>  [Ink(0xedb568, 215), Ink(0xc69cef, 183), Ink(0x67cec4, 80), Ink(0x86c577, 114), Ink(0x76adf5, 111), Ink(0xf57979, 210)],
            MisanthropicLight => [Ink(0x996000, 130), Ink(0x8542a5, 91), Ink(0x007979, 30), Ink(0x237631, 28), Ink(0x235fb3, 25), Ink(0xb72d43, 124)],
            RosePine =>          [Ink(0xf6c177, 222), Ink(0xc4a7e7, 183), Ink(0x9ccfd8, 152), Ink(0x84cf98, 114), Ink(0x80b9ed, 111), Ink(0xeb6f92, 204)],
            Mocha =>             [Ink(0xf9e2af, 223), Ink(0xcba6f7, 183), Ink(0x94e2d5, 116), Ink(0xa6e3a1, 150), Ink(0x89b4fa, 111), Ink(0xf38ba8, 211)],
            Macchiato =>         [Ink(0xeed49f, 222), Ink(0xc6a0f6, 183), Ink(0x8bd5ca, 116), Ink(0xa6da95, 150), Ink(0x8aadf4, 111), Ink(0xed8796, 210)],
            Frappe =>            [Ink(0xe5c890, 222), Ink(0xca9ee6, 182), Ink(0x81c8be, 115), Ink(0xa6d189, 150), Ink(0x8caaee, 111), Ink(0xe78284, 210)],
            Latte =>             [Ink(0x965900, 130), Ink(0x8839ef, 93), Ink(0x007573, 30), Ink(0x368425, 28), Ink(0x1e66f5, 26), Ink(0xd20f39, 160)],
            Midnight =>          [Ink(0xffdf60, 221), Ink(0xe69dff, 213), Ink(0x50ffff, 51), Ink(0x63ff89, 84), Ink(0x69bdff, 75), Ink(0xff7676, 210)],
        }
    }
}

impl Theme {
    pub(crate) fn changelist_color(&self, slot: u8) -> Color {
        use Color::*;
        let i = usize::from(slot.clamp(1, 6) - 1);
        self.ink(
            self.name.change_inks()[i],
            [Yellow, Magenta, Cyan, Green, Blue, Red][i],
        )
    }

    pub(crate) fn changelist_style(&self, slot: u8, inactive: bool) -> Style {
        let style = self.page().fg(self.changelist_color(slot));
        // Keep the full contrast of the ink. Inactive marks use a broken
        // stroke in the lane and never receive the active weight.
        if inactive || self.tier == Tier::T0 {
            style
        } else {
            style.add_modifier(Modifier::BOLD)
        }
    }

    pub(crate) const CHANGE_OVERVIEW_ROLE: Role = Role::Accent;

    pub(crate) fn change_added_color(&self) -> Color {
        self.changelist_color(4)
    }
    pub(crate) fn change_modified_color(&self) -> Color {
        self.changelist_color(5)
    }
    pub(crate) fn change_deleted_color(&self) -> Color {
        self.changelist_color(6)
    }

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

    pub(crate) fn heading_style(theme: &Theme, level: u8) -> Style {
        let mono = theme.tier == Tier::T0;
        let ink = if mono {
            Style::new()
        } else {
            Style::new().fg(match level {
                1 | 2 => theme.color(Role::Accent),
                3 => theme.editor_text_fg(),
                _ => theme.color(Role::Subtext),
            })
        };
        if level <= 4 {
            ink.add_modifier(Modifier::BOLD)
        } else {
            ink
        }
    }
    pub(crate) fn page_mark(&self) -> Style {
        if self.tier == Tier::T0 {
            return Style::new();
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
        if self.tier == Tier::T0 {
            return self.key_label_style();
        }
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

impl PaletteName {
    // Newest to oldest. Tune indexed stops independently: nearest-color
    // rounding can collapse neighboring ages on the xterm cube.
    #[rustfmt::skip]
    fn blame_age_bg(self) -> [Ink; 5] {
        use PaletteName::*;
        match self {
            MisanthropicDark   => [Ink(0x306abd, 26), Ink(0x295590, 25), Ink(0x253f68, 24), Ink(0x212d43, 239), Ink(0x141413, 233)],
            MisanthropicLight  => [Ink(0x77ace0, 75), Ink(0x99bfe6, 111), Ink(0xbad3eb, 153), Ink(0xdbe7f0, 189), Ink(0xfaf9f5, 231)],
            RosePine           => [Ink(0x7554aa, 62), Ink(0x5a4386, 61), Ink(0x423367, 60), Ink(0x2d2546, 239), Ink(0x191724, 234)],
            Mocha              => [Ink(0x306abd, 26), Ink(0x295590, 25), Ink(0x253f68, 24), Ink(0x212d43, 239), Ink(0x1e1e2e, 235)],
            Macchiato          => [Ink(0x4865bc, 62), Ink(0x3d5298, 61), Ink(0x343f73, 60), Ink(0x2b3252, 239), Ink(0x24273a, 236)],
            Frappe             => [Ink(0x406bc8, 62), Ink(0x3a59a1, 61), Ink(0x37487d, 60), Ink(0x333e60, 239), Ink(0x303446, 237)],
            Latte              => [Ink(0x75abed, 75), Ink(0x95bef2, 111), Ink(0xb6d2f3, 153), Ink(0xd7e5f4, 189), Ink(0xeff1f5, 255)],
            Midnight           => [Ink(0x1871cd, 26), Ink(0x1059bf, 25), Ink(0x0a41ac, 20), Ink(0x05269b, 19), Ink(0x000087, 18)],
        }
    }
}

impl Theme {
    pub(crate) fn blame_age_style(&self, bucket: u8, _surface: Style) -> Style {
        match self.tier {
            Tier::T0 => Style::new(),
            Tier::T1 if bucket <= 1 => Style::new().fg(Color::White).add_modifier(Modifier::BOLD),
            Tier::T1 => Style::new().fg(Color::Reset),
            Tier::T2 | Tier::T3 => {
                self.blame_tint(self.name.blame_age_bg()[usize::from(bucket.clamp(1, 5) - 1)])
            }
        }
    }

    pub(crate) fn blame_uncommitted_style(&self, _surface: Style) -> Style {
        match self.tier {
            Tier::T0 => Style::new(),
            Tier::T1 => Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD),
            Tier::T2 | Tier::T3 => self.blame_tint(if self.is_light() {
                Ink(0xffdfab, 223)
            } else {
                Ink(0x674121, 58)
            }),
        }
    }

    fn blame_tint(&self, bg: Ink) -> Style {
        let fg = if self.is_light() {
            Ink(0x080808, 232)
        } else {
            Ink(0xffffff, 231)
        };
        Style::new()
            .fg(self.ink(fg, Color::Reset))
            .bg(self.ink(bg, Color::Reset))
    }
}

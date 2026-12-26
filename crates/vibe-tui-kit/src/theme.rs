#![deny(unsafe_code)]
//! Explicit rendering capabilities and semantic styles.
use ratatui_core::style::{Color, Modifier, Style};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UiTier {
    T0,
    T3,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UiLang {
    Ru,
    En,
}

impl UiLang {
    pub const fn tr<'a>(self, en: &'a str, ru: &'a str) -> &'a str {
        match self {
            Self::Ru => ru,
            Self::En => en,
        }
    }
}

/// Default styles leave all terminal attributes unset, including reset colors.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct UiTokens {
    pub wallpaper: Style,
    pub window_active: Style,
    pub window_inactive: Style,
    pub close: Style,
    pub minimize: Style,
    pub maximize: Style,
    pub ribbon: Style,
    pub key_tip: Style,
    pub slim_bar: Style,
    pub dock: Style,
    pub dock_active: Style,
    pub overlay: Style,
    pub hud: Style,
    pub search: Style,
    pub launcher: Style,
    pub selection: Style,
    pub settings_inspector: Style,
}

pub mod palette {
    use super::Color;
    pub const BG: Color = Color::Rgb(0x15, 0x14, 0x1b);
    pub const BAR: Color = Color::Rgb(0x1f, 0x1d, 0x28);
    pub const PANEL: Color = Color::Rgb(0x1b, 0x1a, 0x22);
    pub const CARD: Color = Color::Rgb(0x23, 0x21, 0x2d);
    pub const CARD2: Color = Color::Rgb(0x2a, 0x28, 0x36);
    pub const SEL: Color = Color::Rgb(0x33, 0x2d, 0x4a);
    pub const ACC: Color = Color::Rgb(0xb4, 0x8c, 0xff);
    pub const ACCD: Color = Color::Rgb(0x6f, 0x58, 0xa8);
    pub const TEAL: Color = Color::Rgb(0x7f, 0xd1, 0xc7);
    pub const TXT: Color = Color::Rgb(0xe8, 0xe4, 0xf0);
    pub const DIM: Color = Color::Rgb(0x8b, 0x86, 0x9a);
    pub const FAINT: Color = Color::Rgb(0x4d, 0x4a, 0x5c);
    pub const GREEN: Color = Color::Rgb(0x8f, 0xd6, 0xa8);
    pub const AMBER: Color = Color::Rgb(0xf2, 0xc4, 0x6b);
    pub const RED: Color = Color::Rgb(0xf0, 0x7a, 0x7a);
    pub const BLUE: Color = Color::Rgb(0x86, 0xb3, 0xf5);
    pub const PINK: Color = Color::Rgb(0xf0, 0xa0, 0xc8);
    pub const ORANGE: Color = Color::Rgb(0xf5, 0xa6, 0x6b);
    pub const BLACK: Color = Color::Rgb(0x00, 0x00, 0x00);
    pub const SHADOW_FG: Color = Color::Rgb(0x08, 0x07, 0x0b);
}

pub fn mix_color(from: Color, to: Color, t: f32) -> Color {
    let (Color::Rgb(r1, g1, b1), Color::Rgb(r2, g2, b2)) = (from, to) else {
        return from;
    };
    let k = t.clamp(0.0, 1.0);
    let mix = |a: u8, b: u8| ((a as f32) * (1.0 - k) + (b as f32) * k).round() as u8;
    Color::Rgb(mix(r1, r2), mix(g1, g2), mix(b1, b2))
}

impl UiTokens {
    pub fn for_tier(tier: UiTier) -> Self {
        match tier {
            UiTier::T0 => Self::default(),
            UiTier::T3 => Self::rose_pine(),
        }
    }

    pub fn rose_pine() -> Self {
        use palette::*;
        let paint = |fg, bg| Style::default().fg(fg).bg(bg);
        Self {
            wallpaper: paint(ACCD, BG),
            window_active: paint(ACC, PANEL),
            window_inactive: paint(FAINT, PANEL),
            close: paint(RED, PANEL),
            minimize: paint(AMBER, PANEL),
            maximize: paint(GREEN, PANEL),
            ribbon: paint(TXT, BAR),
            key_tip: paint(BG, ACC).add_modifier(Modifier::BOLD),
            slim_bar: paint(DIM, BAR),
            dock: paint(TXT, BAR),
            dock_active: paint(ACC, CARD2),
            overlay: paint(TXT, CARD),
            hud: paint(TXT, CARD2),
            search: paint(TEAL, BG),
            launcher: paint(TXT, PANEL),
            selection: paint(TXT, SEL),
            settings_inspector: paint(DIM, PANEL),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monochrome_has_no_style_commands() {
        let t = UiTokens::for_tier(UiTier::T0);
        for style in [
            t.wallpaper,
            t.window_active,
            t.window_inactive,
            t.close,
            t.minimize,
            t.maximize,
            t.ribbon,
            t.key_tip,
            t.slim_bar,
            t.dock,
            t.dock_active,
            t.overlay,
            t.hud,
            t.search,
            t.launcher,
            t.selection,
            t.settings_inspector,
        ] {
            assert_eq!(style, Style::default());
        }
    }

    #[test]
    fn rose_pine_chrome() {
        let t = UiTokens::for_tier(UiTier::T3);
        assert_eq!(t.wallpaper.bg, Some(Color::Rgb(21, 20, 27)));
        assert_eq!(t.window_active.fg, Some(Color::Rgb(180, 140, 255)));
        assert_ne!(t.window_active, t.window_inactive);
        assert_eq!(t.selection.bg, Some(Color::Rgb(51, 45, 74)));
    }
}

/// MisanthropicLight roles and rainbow slots, shared without a CLI dependency.
pub mod light_palette {
    use super::Color;
    pub const BG: Color = Color::Rgb(250, 249, 245);
    pub const PANEL: Color = Color::Rgb(240, 238, 230);
    pub const CARD: Color = Color::Rgb(229, 226, 215);
    pub const BAR: Color = Color::Rgb(229, 226, 215);
    pub const CARD2: Color = Color::Rgb(240, 238, 230);
    pub const SEL: Color = Color::Rgb(217, 119, 87);
    pub const TXT: Color = Color::Rgb(20, 20, 19);
    pub const DIM: Color = Color::Rgb(94, 93, 89);
    pub const FAINT: Color = Color::Rgb(135, 133, 126);
    pub const ACC: Color = Color::Rgb(193, 95, 60);
    pub const ACCD: Color = Color::Rgb(158, 80, 30);
    pub const TEAL: Color = Color::Rgb(47, 111, 109);
    pub const AMBER: Color = Color::Rgb(166, 109, 31);
    pub const RED: Color = Color::Rgb(181, 51, 51);
    pub const BLUE: Color = Color::Rgb(55, 0, 175);
    pub const GREEN: Color = Color::Rgb(50, 116, 82);
    pub const PINK: Color = Color::Rgb(167, 62, 105);
    pub const ORANGE: Color = Color::Rgb(158, 80, 30);
}

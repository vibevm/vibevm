//! Explicit rendering capabilities and semantic styles.
use ratatui_core::style::{Color, Style};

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

impl UiTokens {
    pub fn for_tier(tier: UiTier) -> Self {
        match tier {
            UiTier::T0 => Self::default(),
            UiTier::T3 => Self::rose_pine(),
        }
    }

    pub fn rose_pine() -> Self {
        use Color::Rgb;
        let base = Rgb(25, 23, 36);
        let paper = Rgb(31, 29, 46);
        let raised = Rgb(38, 35, 58);
        let muted = Rgb(110, 106, 134);
        let subtext = Rgb(144, 140, 170);
        let text = Rgb(224, 222, 244);
        let accent = Rgb(196, 167, 231);
        let love = Rgb(235, 111, 146);
        let gold = Rgb(246, 193, 119);
        let foam = Rgb(156, 207, 216);
        let rose = Rgb(235, 188, 186);
        let paint = |fg, bg| Style::default().fg(fg).bg(bg);
        Self {
            wallpaper: paint(muted, base),
            window_active: paint(accent, raised),
            window_inactive: paint(muted, paper),
            close: paint(love, raised),
            minimize: paint(gold, raised),
            maximize: paint(foam, raised),
            ribbon: paint(text, paper),
            key_tip: paint(base, gold),
            slim_bar: paint(subtext, base),
            dock: paint(text, raised),
            dock_active: paint(base, foam),
            overlay: paint(text, raised),
            hud: paint(rose, paper),
            search: paint(foam, base),
            launcher: paint(text, paper),
            selection: paint(base, accent),
            settings_inspector: paint(subtext, paper),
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
        assert_eq!(t.wallpaper.bg, Some(Color::Rgb(25, 23, 36)));
        assert_eq!(t.window_active.fg, Some(Color::Rgb(196, 167, 231)));
        assert_ne!(t.window_active, t.window_inactive);
        assert_eq!(t.selection.bg, t.window_active.fg);
    }
}

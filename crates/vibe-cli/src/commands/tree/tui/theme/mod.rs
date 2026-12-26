#![deny(unsafe_code)]

//! The single source of colour, style, and glyphs for the TUI (PROP-037 §2.2 —
//! "the CSS"). A restyle touches only this module; no component hard-codes a
//! [`Color`]. Colour flows through a data-driven [`Palette`] of semantic
//! [`Role`] tokens (PROP-037 §2.2.1), glyphs through a [`Glyphs`] set (§2.2.2),
//! and both are carried by one [`Theme`] value-type that projects onto the
//! detected rendering [`Tier`] (§2.2.3).
//!
//! ## The theme is threaded, not global (PROP-037 §9)
//!
//! Every component takes the active [`Theme`] *by reference* — there is no
//! process-wide default singleton. [`App`](super::state::App) owns the one
//! `Theme`, built from the resolved settings (palette + tier) on launch
//! ([`super::settings`]), and hands `&Theme` down through every render call.
//! The palette is therefore genuinely switchable: change `vibe.tree.palette`,
//! relaunch, and the whole UI re-skins. [`Theme::default`] (Misanthropic Dark, Tier 3)
//! remains the fallback for tests and the no-settings path.
//!
//! [`Color`]: ratatui_core::style::Color

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-037#theme");
use ratatui_core::style::{Color, Modifier, Style};
use specmark::spec;
// The flat `theme::` aliases for the submodule API. The primary types
// (`Theme`, `Role`, `Palette`, `Rgb`, `Tier`, `Glyphs`, `PaletteName`,
// `project_color`) compose the surface every component reaches through a
// `&Theme`; the per-palette structs and `resolve` are the registration points
// a palette identity flows through.
#[allow(unused_imports)]
pub use glyphs::Glyphs;
pub use palette::{Palette, Rgb, Role};
#[allow(unused_imports)]
pub use palettes::{
    Frappe, Latte, Macchiato, Midnight, MisanthropicDark, MisanthropicLight, Mocha, PaletteName,
    RosePine, resolve,
};
#[allow(unused_imports)]
pub use syntax::SyntaxToken;
use syntax_contrast::contrast_ratio as contrast;
pub use syntax_themes::SyntaxTheme;
#[allow(unused_imports)]
pub use tier::{Tier, detect_tier, project_color};

// The submodules are public so the palette, glyph, and tier vocabulary remains
// available under `theme::*` as well as through the curated re-exports above.
pub mod color_css;
mod diff_roles;
mod family_palettes;
pub(crate) mod focus;
pub mod glyphs;
pub mod i18n_catalog;
pub mod palette;
pub mod palettes;
#[cfg(test)]
mod role_invariants_tests;
mod roles;
mod section_roles;
mod sheet_roles;
pub mod syntax;
mod syntax_contrast;
mod syntax_themes;
pub mod tier;
#[cfg(test)]
mod w2_t2_hue_tests;
pub mod worktree_color;

// ---------------------------------------------------------------------------
// Theme — the single source of truth (PROP-037 §1.4, §2.2)
// ---------------------------------------------------------------------------

/// The one value-type every component takes by reference (PROP-037 §2.2). It
/// bundles the active [`Palette`] (semantic role → colour), the active
/// [`Glyphs`] set (tier-appropriate vocabulary), and the detected [`Tier`]; its
/// [`color`](Theme::color) method is the only route from a [`Role`] to a
/// [`Color`], projecting onto the tier so a component never branches on
/// terminal capability itself.
pub struct Theme {
    name: PaletteName,
    palette: Box<dyn Palette>,
    syntax_theme: SyntaxTheme,
    syntax_styles: [Style; 16],
    diff_syntax_styles: [Style; 16],
    glyphs: Glyphs,
    tier: Tier,
}

impl Theme {
    /// Build a theme for a named palette at a detected tier. Tier ≥ 1 gets the
    /// Unicode [`Glyphs::rich`] vocabulary; Tier 0 falls back to
    /// [`Glyphs::ascii`].
    #[must_use]
    pub fn new(name: PaletteName, tier: Tier) -> Self {
        Self::new_with_syntax(name, SyntaxTheme::FlatVibrant, tier)
    }

    #[must_use]
    pub fn new_with_syntax(name: PaletteName, syntax_theme: SyntaxTheme, tier: Tier) -> Self {
        let palette = palettes::resolve(name);
        let syntax_styles = syntax_theme.styles(name, &*palette, tier);
        let glyphs = if tier >= Tier::T1 {
            Glyphs::rich()
        } else {
            Glyphs::ascii()
        };
        let mut theme = Self {
            name,
            palette,
            syntax_theme,
            syntax_styles,
            diff_syntax_styles: syntax_styles,
            glyphs,
            tier,
        };
        theme.prepare_diff_syntax();
        theme
    }

    /// Resolve a [`Role`] to its projected [`Color`] for this theme's tier
    /// (PROP-037 §2.2.3). The only route a component has from a semantic role
    /// to a terminal colour.
    #[spec(implements = "spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-037#rendering-tiers")]
    #[must_use]
    pub fn color(&self, role: Role) -> Color {
        project_color(
            self.palette.role(role),
            role,
            self.tier,
            self.palette.is_light(),
        )
    }

    pub fn syntax_theme(&self) -> SyntaxTheme {
        self.syntax_theme
    }

    /// Project a semantic syntax capture onto the active rendering tier.
    #[must_use]
    pub fn syntax_style(&self, token: SyntaxToken) -> Style {
        self.syntax_styles[token.index()]
    }

    /// The active palette's display name (e.g. `"rose-pine"`,
    /// `"catppuccin-mocha"`).
    #[must_use]
    pub fn palette_name(&self) -> &'static str {
        self.palette.name()
    }

    /// The active rendering tier.
    #[must_use]
    pub fn tier(&self) -> Tier {
        self.tier
    }

    /// Whether the active palette is a light-background palette.
    #[must_use]
    pub fn is_light(&self) -> bool {
        self.palette.is_light()
    }

    /// The active glyph set — the vocabulary components stamp into borders,
    /// tree connectors, and flag cells (PROP-037 §2.2.2).
    #[must_use]
    pub fn glyphs(&self) -> &Glyphs {
        &self.glyphs
    }

    #[must_use]
    pub fn uses_unicode_frames(&self) -> bool {
        self.glyphs.corner_tl != "+"
    }

    /// Frame capability is independent of colour support (e.g. UTF-8 with NO_COLOR).
    #[must_use]
    pub fn with_unicode_frames(mut self, unicode: bool) -> Self {
        self.glyphs = if unicode {
            Glyphs::rich()
        } else {
            Glyphs::ascii()
        };
        self
    }

    #[must_use]
    pub(crate) fn role_rgb(&self, role: Role) -> Rgb {
        self.palette.role(role)
    }

    #[must_use]
    pub(crate) fn modal_surface_rgb(&self) -> Rgb {
        if self.palette_name() == MisanthropicDark.name() {
            return Rgb(43, 42, 38);
        }
        let a = self.role_rgb(Role::Surface0);
        let b = self.role_rgb(Role::Surface1);
        let mix = |x: u8, y: u8| ((44 * u16::from(x) + 56 * u16::from(y) + 50) / 100) as u8;
        Rgb(mix(a.0, b.0), mix(a.1, b.1), mix(a.2, b.2))
    }

    /// Raised modal fill; ordinary panels retain the Surface0 token.
    #[must_use]
    pub fn modal_surface(&self) -> Style {
        Style::new()
            .bg(project_color(
                self.modal_surface_rgb(),
                Role::Surface0,
                self.tier,
                self.is_light(),
            ))
            .fg(self.color(Role::Text))
    }

    // --- the "CSS": the only styles components use ------------------------

    /// Plain body text.
    #[must_use]
    pub fn text(&self) -> Style {
        Style::new().fg(self.color(Role::Text))
    }

    /// A muted secondary line — hints, "why disabled" reasons, chrome.
    #[must_use]
    pub fn dim(&self) -> Style {
        Style::new().fg(self.color(Role::Muted))
    }

    /// The accent colour (an active key label, a marker).
    #[must_use]
    pub fn accent(&self) -> Style {
        Style::new().fg(self.color(Role::Accent))
    }

    /// A panel / window title in the border.
    #[must_use]
    pub fn title(&self) -> Style {
        Style::new()
            .fg(self.color(Role::Accent))
            .add_modifier(Modifier::BOLD)
    }

    /// The selection bar (a highlighted row): base text on the accent ground.
    #[must_use]
    pub fn selection(&self) -> Style {
        self.highlight()
            .fg(self.color(Role::Base))
            .bg(self.color(Role::Accent))
            .add_modifier(Modifier::BOLD)
    }

    /// A subtler selection for the main table (surface fill, accent text) so
    /// the tree stays readable over a themed terminal background.
    #[must_use]
    pub fn row_selection(&self) -> Style {
        self.highlight()
            .fg(self.color(Role::Accent))
            .bg(self.color(Role::Surface1))
            .add_modifier(Modifier::BOLD)
    }

    /// A modal window's solid background (painted under `ratatui_widgets::clear`).
    #[must_use]
    pub fn panel(&self) -> Style {
        Style::new()
            .bg(self.color(Role::Base))
            .fg(self.color(Role::Text))
    }

    /// A rounded panel border.
    #[must_use]
    pub fn border(&self) -> Style {
        Style::new().fg(self.color(Role::Border))
    }

    /// The top status bar.
    #[must_use]
    pub fn status_bar(&self) -> Style {
        Style::new()
            .bg(self.color(Role::Surface0))
            .fg(self.color(Role::Subtext))
    }

    /// A status-bar value (highlighted over the bar).
    #[must_use]
    pub fn status_value(&self) -> Style {
        Style::new()
            .bg(self.color(Role::Surface0))
            .fg(self.color(Role::Text))
            .add_modifier(Modifier::BOLD)
    }

    /// The table header row.
    #[must_use]
    pub fn header(&self) -> Style {
        Style::new()
            .fg(self.color(Role::Accent))
            .add_modifier(Modifier::BOLD)
    }

    /// The colour of a load-type cell (`static` / `dynamic` / `none`).
    #[must_use]
    pub fn load(&self, load: &str) -> Style {
        let role = match load {
            "static" => Role::Foam,
            "dynamic" => Role::Accent,
            "none" => Role::Muted,
            _ => Role::Subtext,
        };
        Style::new().fg(self.color(role))
    }

    /// An unset flag (`○`).
    #[must_use]
    pub fn flag_off(&self) -> Style {
        Style::new().fg(self.color(Role::Surface1))
    }

    /// A footer key label (the `F1`, `Enter`, … glyph).
    #[must_use]
    pub fn key(&self) -> Style {
        Style::new().fg(self.color(Role::Accent))
    }

    /// A footer key's description.
    #[must_use]
    pub fn key_desc(&self) -> Style {
        Style::new().fg(self.color(Role::Subtext))
    }

    /// Destructive action text.
    #[must_use]
    pub fn danger(&self) -> Style {
        Style::new()
            .fg(self.danger_color())
            .add_modifier(Modifier::BOLD)
    }

    /// Destructive action badge.
    #[must_use]
    pub fn danger_badge(&self) -> Style {
        self.contrasting_fill(self.danger_color(), self.danger_rgb(), false)
            .add_modifier(Modifier::BOLD)
    }

    /// Destructive dialog border.
    #[must_use]
    pub fn danger_border(&self) -> Style {
        Style::new().fg(self.danger_color())
    }

    /// Successful action text.
    #[must_use]
    pub fn success(&self) -> Style {
        Style::new()
            .fg(self.color(Role::Foam))
            .add_modifier(Modifier::BOLD)
    }

    fn highlight(&self) -> Style {
        if self.tier == Tier::T0 {
            Style::new().add_modifier(Modifier::REVERSED)
        } else {
            Style::new()
        }
    }

    /// Use neutral surfaces for subdued badges and choose readable ink after projection.
    #[must_use]
    pub fn badge(&self, role: Role) -> Style {
        let neutral = matches!(
            role,
            Role::Muted
                | Role::Base
                | Role::Surface0
                | Role::Surface1
                | Role::Paper
                | Role::ButtonOff
                | Role::Border
        );
        let background = if neutral { Role::Surface1 } else { role };
        self.contrasting_fill(self.color(background), self.role_rgb(background), neutral)
    }

    fn contrasting_fill(&self, bg: Color, fallback: Rgb, neutral: bool) -> Style {
        let style = self.highlight().bg(bg);
        let bg_rgb = projected_rgb(bg).unwrap_or(fallback);
        let inks = if neutral {
            [Role::Text, Role::Base]
        } else {
            [Role::Base, Role::Text]
        };
        for ink in inks {
            let fg = self.color(ink);
            let rgb = projected_rgb(fg).unwrap_or_else(|| self.palette.role(ink));
            if contrast(rgb, bg_rgb) >= 4.5 {
                return style.fg(fg);
            }
        }
        let black = Rgb(0, 0, 0);
        let white = Rgb(255, 255, 255);
        let use_black = contrast(black, bg_rgb) >= contrast(white, bg_rgb);
        let pole = if use_black { black } else { white };
        let ink = if use_black == self.is_light() {
            Role::Text
        } else {
            Role::Base
        };
        style.fg(project_color(pole, ink, self.tier, self.is_light()))
    }

    /// Elevated panel surface.
    #[must_use]
    pub fn surface(&self) -> Style {
        Style::new()
            .bg(self.color(Role::Surface0))
            .fg(self.color(Role::Text))
    }

    /// Secondary text on an elevated panel.
    #[must_use]
    #[cfg(test)]
    pub fn surface_muted(&self) -> Style {
        Style::new()
            .bg(self.color(Role::Surface0))
            .fg(self.color(Role::Subtext))
    }

    /// Editor line-number gutter.
    #[must_use]
    pub fn editor_gutter(&self) -> Style {
        Style::new()
            .bg(self.color(Role::Surface0))
            .fg(self.color(Role::Muted))
    }

    /// Inline or block code surface.
    #[must_use]
    pub fn code(&self) -> Style {
        Style::new()
            .bg(self.color(Role::Surface1))
            .fg(self.color(Role::Foam))
    }

    /// A validation warning — an inline schema-violation marker (PROP-041 §6
    /// `#validation-feedback`). Composes the warm `Gold` role so a violation
    /// reads as cautionary without being alarming (a deprecation hint or an
    /// out-of-range value); a harder error shade is a later addition.
    #[must_use]
    pub fn warning(&self) -> Style {
        Style::new().fg(self.color(Role::Gold))
    }
}

fn projected_rgb(color: Color) -> Option<Rgb> {
    match color {
        Color::Rgb(r, g, b) => Some(Rgb(r, g, b)),
        Color::Indexed(i @ 16..=255) => Some(tier::indexed_rgb(i)),
        _ => None,
    }
}

impl Default for Theme {
    fn default() -> Self {
        Theme::new(PaletteName::MisanthropicDark, Tier::T3)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_theme_is_misanthropic_dark_and_t0_selection_is_reversed() {
        assert_eq!(Theme::default().palette_name(), "misanthropic-dark");
        let t = Theme::new(PaletteName::MisanthropicDark, Tier::T0);
        assert!(t.selection().add_modifier.contains(Modifier::REVERSED));
        assert!(t.row_selection().add_modifier.contains(Modifier::REVERSED));
    }

    #[test]
    fn all_palettes_all_roles_badges_exceed_wcag_aa_contrast_at_t3_and_t2() {
        use PaletteName::*;
        use Role::*;
        for name in [
            RosePine,
            Mocha,
            Macchiato,
            Frappe,
            Latte,
            MisanthropicDark,
            MisanthropicLight,
            Midnight,
        ] {
            for tier in [Tier::T3, Tier::T2] {
                let theme = Theme::new(name, tier);
                for role in [
                    Base, Surface0, Surface1, Muted, Subtext, Text, Accent, Love, Gold, Foam, Rose,
                    Selection, Border, Paper, ButtonOn, ButtonOff, VibeOrange,
                ] {
                    let badge = theme.badge(role);
                    let fg = badge.fg.and_then(projected_rgb).unwrap();
                    let bg = badge.bg.and_then(projected_rgb).unwrap();
                    assert!(
                        contrast(fg, bg) >= 4.5,
                        "{name:?} {tier:?} {role:?}: {fg:?} on {bg:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn semantic_styles_project_all_tiers() {
        for tier in [Tier::T0, Tier::T1, Tier::T2, Tier::T3] {
            let t = Theme::new(PaletteName::RosePine, tier);
            assert_eq!(t.danger().fg, Some(t.danger_color()));
            assert!(t.danger().add_modifier.contains(Modifier::BOLD));
            assert_eq!(t.danger_badge().bg, Some(t.danger_color()));
            assert_eq!(t.danger_border().fg, Some(t.danger_color()));
            assert_eq!(t.success().fg, Some(t.color(Role::Foam)));
            assert_eq!(t.badge(Role::Muted).bg, Some(t.color(Role::Surface1)));
            assert_eq!(t.badge(Role::Muted).fg, Some(t.color(Role::Text)));
            assert_eq!(t.surface().bg, Some(t.color(Role::Surface0)));
            assert_eq!(t.surface_muted().fg, Some(t.color(Role::Subtext)));
            assert_eq!(t.editor_gutter().fg, Some(t.color(Role::Muted)));
            assert_eq!(t.code().bg, Some(t.color(Role::Surface1)));
        }
    }

    #[test]
    fn default_theme_is_misanthropic_dark_t3() {
        let t = Theme::default();
        assert_eq!(t.palette_name(), "misanthropic-dark");
        assert_eq!(t.tier(), Tier::T3);
        assert!(!t.is_light());
    }

    #[test]
    fn color_projects_truecolor_at_t3() {
        let t = Theme::new(PaletteName::RosePine, Tier::T3);
        assert_eq!(t.color(Role::Accent), Color::Rgb(196, 167, 231));
        assert_eq!(t.color(Role::Base), Color::Rgb(25, 23, 36));
    }

    #[test]
    fn color_degrades_with_tier() {
        let t3 = Theme::new(PaletteName::RosePine, Tier::T3);
        let t1 = Theme::new(PaletteName::RosePine, Tier::T1);
        let t0 = Theme::new(PaletteName::RosePine, Tier::T0);
        assert_eq!(t3.color(Role::Accent), Color::Rgb(196, 167, 231));
        assert_eq!(t1.color(Role::Accent), Color::Magenta);
        assert_eq!(t0.color(Role::Accent), Color::Reset);
    }

    #[test]
    fn tier0_gets_ascii_glyphs_tier1_gets_rich() {
        let t0 = Theme::new(PaletteName::RosePine, Tier::T0);
        let t1 = Theme::new(PaletteName::RosePine, Tier::T1);
        assert_eq!(t0.glyphs().fold_collapsed, "+");
        assert_eq!(t1.glyphs().fold_collapsed, "▸");
    }

    #[test]
    fn load_style_matches_role() {
        let t = Theme::new(PaletteName::RosePine, Tier::T3);
        assert_eq!(t.load("static").fg, t.color(Role::Foam).into());
        assert_eq!(t.load("dynamic").fg, t.color(Role::Accent).into());
        assert_eq!(t.load("none").fg, t.color(Role::Muted).into());
        assert_eq!(t.load("?").fg, t.color(Role::Subtext).into());
    }

    #[test]
    fn latte_theme_is_light_and_projects() {
        let t = Theme::new(PaletteName::Latte, Tier::T3);
        assert!(t.is_light());
        assert_eq!(t.color(Role::Base), Color::Rgb(239, 241, 245));
        // T1 polarity inverts on a light palette.
        let t1 = Theme::new(PaletteName::Latte, Tier::T1);
        assert_eq!(t1.color(Role::Text), Color::Black);
    }

    /// Rosé Pine is byte-identical to the former legacy colour-const
    /// surface — the canonical-locked Rosé Pine base roles (R8 fidelity).
    #[test]
    fn theme_roles_match_canonical_rose_pine() {
        let t = Theme::new(PaletteName::RosePine, Tier::T3);
        assert_eq!(t.color(Role::Base), Color::Rgb(25, 23, 36));
        assert_eq!(t.color(Role::Surface0), Color::Rgb(31, 29, 46));
        assert_eq!(t.color(Role::Surface1), Color::Rgb(38, 35, 58));
        assert_eq!(t.color(Role::Muted), Color::Rgb(110, 106, 134));
        assert_eq!(t.color(Role::Subtext), Color::Rgb(144, 140, 170));
        assert_eq!(t.color(Role::Text), Color::Rgb(224, 222, 244));
        assert_eq!(t.color(Role::Accent), Color::Rgb(196, 167, 231));
        assert_eq!(t.color(Role::Love), Color::Rgb(235, 111, 146));
        assert_eq!(t.color(Role::Gold), Color::Rgb(246, 193, 119));
        assert_eq!(t.color(Role::Foam), Color::Rgb(156, 207, 216));
        assert_eq!(t.color(Role::Rose), Color::Rgb(235, 188, 186));
    }
}

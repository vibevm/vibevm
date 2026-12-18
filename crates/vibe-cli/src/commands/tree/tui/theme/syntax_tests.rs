#![deny(unsafe_code)]

use ratatui_core::style::{Color, Modifier};

use super::SyntaxToken;
use crate::commands::tree::tui::theme::{PaletteName, Theme, Tier};

#[test]
fn syntax_style_projects_every_token_across_all_palettes_and_tiers() {
    let palettes = [
        PaletteName::RosePine,
        PaletteName::Mocha,
        PaletteName::Macchiato,
        PaletteName::Frappe,
        PaletteName::Latte,
        PaletteName::MisanthropicDark,
        PaletteName::MisanthropicLight,
        PaletteName::Midnight,
    ];
    assert!(SyntaxToken::ALL.len() >= 12);

    for palette in palettes {
        let t3 = Theme::new(palette, Tier::T3);
        let t2 = Theme::new(palette, Tier::T2);
        let t1 = Theme::new(palette, Tier::T1);
        let t0 = Theme::new(palette, Tier::T0);

        for &token in SyntaxToken::ALL {
            assert!(matches!(t3.syntax_style(token).fg, Some(Color::Rgb(..))));
            assert!(matches!(t2.syntax_style(token).fg, Some(Color::Indexed(_))));
            assert!(t1.syntax_style(token).fg.is_some());
            assert_eq!(t0.syntax_style(token).fg, Some(Color::Reset));
        }

        // T0 preserves structural hierarchy via modifiers alone.
        assert!(
            t0.syntax_style(SyntaxToken::Keyword)
                .add_modifier
                .contains(Modifier::BOLD)
        );
        assert!(
            t0.syntax_style(SyntaxToken::Comment)
                .add_modifier
                .contains(Modifier::ITALIC)
        );
        assert!(
            t0.syntax_style(SyntaxToken::String)
                .add_modifier
                .contains(Modifier::UNDERLINED)
        );
    }
}

#[test]
fn calm_uses_source_palette_and_shares_equal_indexed_shades() {
    use super::super::{Role, SyntaxTheme};
    let ui = PaletteName::Mocha;
    let calm = SyntaxTheme::Calm(ui);
    let theme = Theme::new_with_syntax(ui, calm, Tier::T3);
    assert_eq!(
        theme.syntax_style(SyntaxToken::Keyword).fg,
        Some(theme.color(Role::Rose))
    );
    let indexed = Theme::new_with_syntax(ui, calm, Tier::T2);
    assert_eq!(
        indexed.syntax_style(SyntaxToken::Keyword).fg,
        indexed.syntax_style(SyntaxToken::Heading).fg
    );
}

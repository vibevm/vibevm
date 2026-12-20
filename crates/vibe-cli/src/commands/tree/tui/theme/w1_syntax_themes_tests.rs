#![deny(unsafe_code)]
use ratatui_core::style::{Color, Modifier};

use crate::commands::tree::tui::settings::{KEY_SYNTAX_THEME, build_schema};
use crate::commands::tree::tui::theme::{
    PaletteName, Rgb, Role, SyntaxTheme, SyntaxToken, Theme, Tier, syntax_contrast::contrast_ratio,
    tier::indexed_rgb,
};

const ALL_PALETTES: [PaletteName; 8] = [
    PaletteName::MisanthropicDark,
    PaletteName::MisanthropicLight,
    PaletteName::RosePine,
    PaletteName::Mocha,
    PaletteName::Macchiato,
    PaletteName::Frappe,
    PaletteName::Latte,
    PaletteName::Midnight,
];

fn expected_floor(ui: PaletteName, st: SyntaxTheme, tok: SyntaxToken) -> f64 {
    if st == SyntaxTheme::Calm(ui) {
        3.0
    } else if tok == SyntaxToken::Comment {
        3.6
    } else {
        4.5
    }
}

#[test]
fn syntax_theme_ids_round_trip_and_default_to_flat_vibrant() {
    assert_eq!(SyntaxTheme::default(), SyntaxTheme::FlatVibrant);
    assert_eq!(SyntaxTheme::ALL.len(), 10);
    for &st in SyntaxTheme::ALL {
        assert_eq!(SyntaxTheme::from_id(st.id()), Some(st));
    }
    assert_eq!(
        SyntaxTheme::parse_or_default("flat-vibrant"),
        SyntaxTheme::FlatVibrant
    );
    assert_eq!(
        SyntaxTheme::parse_or_default("super-vibrant"),
        SyntaxTheme::SuperVibrant
    );
    assert_eq!(
        SyntaxTheme::parse_or_default("catppuccin-latte"),
        SyntaxTheme::Calm(PaletteName::Latte)
    );
    assert_eq!(
        SyntaxTheme::parse_or_default("bogus"),
        SyntaxTheme::FlatVibrant
    );
    assert_eq!(KEY_SYNTAX_THEME, "vibe.tree.syntax-theme");

    let schema = build_schema();
    let entry = schema
        .get(KEY_SYNTAX_THEME)
        .expect("vibe.tree.syntax-theme registered in tree settings schema");
    assert_eq!(
        entry.default.as_ref().and_then(toml::Value::as_str),
        Some("flat-vibrant")
    );
    assert_eq!(schema.len(), 57);
}

#[test]
fn approved_flat_vibrant_shades_and_all_1280_t3_contrast_checks_pass() {
    let dark = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    assert_eq!(dark.syntax_theme(), SyntaxTheme::FlatVibrant);
    assert_eq!(
        dark.syntax_style(SyntaxToken::Keyword).fg,
        Some(Color::Rgb(0xf5, 0x9a, 0xc5))
    );
    assert_eq!(
        dark.syntax_style(SyntaxToken::Type).fg,
        Some(Color::Rgb(0x73, 0xcf, 0xf1))
    );
    assert_eq!(
        dark.syntax_style(SyntaxToken::Function).fg,
        Some(Color::Rgb(0xe0, 0xc5, 0x72))
    );
    assert_eq!(
        dark.syntax_style(SyntaxToken::String).fg,
        Some(Color::Rgb(0x96, 0xd0, 0x89))
    );
    assert_eq!(
        dark.syntax_style(SyntaxToken::Number).fg,
        Some(Color::Rgb(0xc5, 0xaa, 0xf7))
    );
    assert_eq!(
        dark.syntax_style(SyntaxToken::Attribute).fg,
        Some(Color::Rgb(0xf5, 0xa5, 0x74))
    );

    for ui in ALL_PALETTES {
        for &st in SyntaxTheme::ALL {
            let theme = Theme::new_with_syntax(ui, st, Tier::T3);
            let bg = theme.role_rgb(Role::Surface0);
            for &tok in SyntaxToken::ALL {
                let Some(Color::Rgb(r, g, b)) = theme.syntax_style(tok).fg else {
                    panic!("T3 syntax fg must be Rgb for {ui:?}/{st:?}/{tok:?}");
                };
                let ratio = contrast_ratio(Rgb(r, g, b), bg);
                let floor = expected_floor(ui, st, tok);
                assert!(
                    ratio + 1e-6 >= floor,
                    "T3 contrast {ratio:.3} < {floor} for {ui:?}/{st:?}/{tok:?}"
                );
            }
        }
    }
}

#[test]
fn constrained_t2_projection_eliminates_unequal_rgb_collisions_and_contrast_misses() {
    for ui in ALL_PALETTES {
        for &st in SyntaxTheme::ALL {
            let t3 = Theme::new_with_syntax(ui, st, Tier::T3);
            let t2 = Theme::new_with_syntax(ui, st, Tier::T2);
            let bg_idx = match t2.color(Role::Surface0) {
                Color::Indexed(i) => i,
                other => panic!("expected T2 Indexed Surface0, got {other:?}"),
            };
            let bg_rgb = indexed_rgb(bg_idx);
            let mut pairs: Vec<(SyntaxToken, Color, u8)> = Vec::new();
            for &tok in SyntaxToken::ALL {
                let fg3 = t3.syntax_style(tok).fg.unwrap();
                let Color::Indexed(idx) = t2.syntax_style(tok).fg.unwrap() else {
                    panic!("T2 syntax fg must be Indexed");
                };
                let ratio = contrast_ratio(indexed_rgb(idx), bg_rgb);
                let floor = expected_floor(ui, st, tok);
                assert!(
                    ratio + 1e-6 >= floor,
                    "T2 contrast {ratio:.3} < {floor} for {ui:?}/{st:?}/{tok:?} (idx {idx})"
                );
                for &(prev_tok, prev_fg3, prev_idx) in &pairs {
                    if prev_fg3 != fg3 {
                        assert_ne!(
                            prev_idx, idx,
                            "T2 collision on idx {idx} between {prev_tok:?} and {tok:?} in {ui:?}/{st:?}"
                        );
                    }
                }
                pairs.push((tok, fg3, idx));
            }
        }
    }
}

#[test]
fn t1_separates_five_vibrant_slots_and_t0_uses_modifiers_only() {
    for ui in [
        PaletteName::MisanthropicDark,
        PaletteName::MisanthropicLight,
    ] {
        for st in [SyntaxTheme::FlatVibrant, SyntaxTheme::SuperVibrant] {
            let t1 = Theme::new_with_syntax(ui, st, Tier::T1);
            let core: Vec<Color> = [
                SyntaxToken::Keyword,
                SyntaxToken::Type,
                SyntaxToken::Function,
                SyntaxToken::String,
                SyntaxToken::Number,
            ]
            .into_iter()
            .map(|tok| t1.syntax_style(tok).fg.unwrap())
            .collect();
            for i in 0..core.len() {
                for j in (i + 1)..core.len() {
                    assert_ne!(core[i], core[j], "T1 collision in {ui:?}/{st:?}: {core:?}");
                }
            }
        }
    }

    let t0 = Theme::new_with_syntax(
        PaletteName::MisanthropicDark,
        SyntaxTheme::FlatVibrant,
        Tier::T0,
    );
    assert_eq!(t0.syntax_style(SyntaxToken::Keyword).fg, Some(Color::Reset));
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
        t0.syntax_style(SyntaxToken::Link)
            .add_modifier
            .contains(Modifier::UNDERLINED)
    );
    assert!(
        t0.syntax_style(SyntaxToken::String)
            .add_modifier
            .contains(Modifier::UNDERLINED)
    );
}

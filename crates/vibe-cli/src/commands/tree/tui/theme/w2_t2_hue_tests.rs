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

const PRIORITY_CHROMATIC: [SyntaxToken; 12] = [
    SyntaxToken::Keyword,
    SyntaxToken::Type,
    SyntaxToken::Function,
    SyntaxToken::String,
    SyntaxToken::Number,
    SyntaxToken::Attribute,
    SyntaxToken::Escape,
    SyntaxToken::Link,
    SyntaxToken::Method,
    SyntaxToken::Constant,
    SyntaxToken::Tag,
    SyntaxToken::Heading,
];

fn linear_channel(c: u8) -> f64 {
    let v = f64::from(c) / 255.0;
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn oklch(Rgb(r, g, b): Rgb) -> (f64, f64, f64) {
    let (r, g, b) = (linear_channel(r), linear_channel(g), linear_channel(b));
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459945 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    let lightness = 0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s;
    let a = 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s;
    let b = 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s;
    (
        lightness,
        a.hypot(b),
        b.atan2(a).to_degrees().rem_euclid(360.0),
    )
}

fn hue_delta_deg(a: f64, b: f64) -> f64 {
    let diff = (a - b).abs().rem_euclid(360.0);
    diff.min(360.0 - diff)
}

#[test]
fn t2_vibrant_chromatic_tokens_preserve_hue_and_avoid_grayscale_collapse() {
    for ui in ALL_PALETTES {
        for st in [SyntaxTheme::FlatVibrant, SyntaxTheme::SuperVibrant] {
            let t3 = Theme::new_with_syntax(ui, st, Tier::T3);
            let t2 = Theme::new_with_syntax(ui, st, Tier::T2);
            let bg_idx = match t2.color(Role::Surface0) {
                ratatui_core::style::Color::Indexed(i) => i,
                other => panic!("expected T2 Surface0 Indexed, got {other:?}"),
            };
            let bg_rgb = indexed_rgb(bg_idx);
            let mut seen: Vec<(Rgb, u8)> = Vec::new();
            for tok in PRIORITY_CHROMATIC {
                let ratatui_core::style::Color::Rgb(r, g, b) = t3.syntax_style(tok).fg.unwrap()
                else {
                    panic!("expected T3 Rgb");
                };
                let target_rgb = Rgb(r, g, b);
                let ratatui_core::style::Color::Indexed(idx) = t2.syntax_style(tok).fg.unwrap()
                else {
                    panic!("expected T2 Indexed");
                };
                let cand = indexed_rgb(idx);
                let (_, tc, th) = oklch(target_rgb);
                let (_, cc, ch) = oklch(cand);
                assert!(
                    idx < 232 && cc >= 0.045,
                    "T2 grayscale/washed collapse for {ui:?}/{st:?}/{tok:?}: idx={idx} chroma={cc:.4} (target={tc:.4})"
                );
                let ratio = contrast_ratio(cand, bg_rgb);
                assert!(
                    ratio + 1e-6 >= 4.5,
                    "T2 contrast {ratio:.3} < 4.5 for {ui:?}/{st:?}/{tok:?} (idx={idx})"
                );
                let is_alias = seen.iter().any(|&(rgb, _)| rgb == target_rgb);
                if !is_alias {
                    let delta = hue_delta_deg(th, ch);
                    let best_possible = (16u8..232)
                        .filter_map(|i| {
                            if seen.iter().any(|&(_, used)| used == i) {
                                return None;
                            }
                            let rgb = indexed_rgb(i);
                            let (_, c, h) = oklch(rgb);
                            (contrast_ratio(rgb, bg_rgb) + 1e-6 >= 4.5 && c >= 0.045)
                                .then(|| hue_delta_deg(th, h))
                        })
                        .fold(f64::INFINITY, f64::min);
                    let limit = (best_possible + 12.0).max(30.0);
                    assert!(
                        delta <= limit,
                        "T2 hue drift {delta:.1} deg > {limit:.1} deg (best feasible unused {best_possible:.1}) for {ui:?}/{st:?}/{tok:?}: T3=({r},{g},{b}) h={th:.1} -> idx={idx} h={ch:.1}"
                    );
                    seen.push((target_rgb, idx));
                }
            }
        }
    }
}

#[test]
fn t2_light_vibrant_regressions_are_eliminated() {
    let flat_light = Theme::new_with_syntax(
        PaletteName::MisanthropicLight,
        SyntaxTheme::FlatVibrant,
        Tier::T2,
    );
    let super_light = Theme::new_with_syntax(
        PaletteName::MisanthropicLight,
        SyntaxTheme::SuperVibrant,
        Tier::T2,
    );
    assert_ne!(
        flat_light.syntax_style(SyntaxToken::Keyword).fg,
        Some(ratatui_core::style::Color::Indexed(95))
    );
    assert_ne!(
        flat_light.syntax_style(SyntaxToken::Method).fg,
        Some(ratatui_core::style::Color::Indexed(239))
    );
    assert_ne!(
        flat_light.syntax_style(SyntaxToken::Attribute).fg,
        Some(ratatui_core::style::Color::Indexed(88))
    );
    assert_ne!(
        super_light.syntax_style(SyntaxToken::Method).fg,
        Some(ratatui_core::style::Color::Indexed(238))
    );
    assert_ne!(
        super_light.syntax_style(SyntaxToken::Attribute).fg,
        Some(ratatui_core::style::Color::Indexed(58))
    );
}

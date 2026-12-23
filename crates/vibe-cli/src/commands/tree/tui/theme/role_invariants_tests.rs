#![deny(unsafe_code)]

use super::syntax_contrast::contrast_ratio as wcag_contrast;
use super::*;

#[path = "sheet_roles_tests.rs"]
mod sheet_roles_tests;

type Lab = [f64; 3];

// sRGB → XYZ, normalized to D65, then CIELAB.
fn lab(Rgb(r, g, b): Rgb) -> Lab {
    let [r, g, b] = [r, g, b].map(|c| {
        let v = f64::from(c) / 255.;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    });
    let [x, y, z] = [
        (0.4124564 * r + 0.3575761 * g + 0.1804375 * b) / 0.95047,
        0.2126729 * r + 0.7151522 * g + 0.072175 * b,
        (0.0193339 * r + 0.119192 * g + 0.9503041 * b) / 1.08883,
    ]
    .map(|v| {
        if v > (6.0_f64 / 29.).powi(3) {
            v.cbrt()
        } else {
            v * 841. / 108. + 4. / 29.
        }
    });
    [116. * y - 16., 500. * (x - y), 200. * (y - z)]
}

fn de76([l, a, b]: Lab, [l2, a2, b2]: Lab) -> f64 {
    (l - l2).hypot(a - a2).hypot(b - b2)
}

// CIEDE2000, unit parametric factors. Hue angles are in degrees.
fn de00([l1, a1, b1]: Lab, [l2, a2, b2]: Lab) -> f64 {
    let rc = |c: f64| (c.powi(7) / (c.powi(7) + 25_f64.powi(7))).sqrt();
    let scale = 1.5 - 0.5 * rc((a1.hypot(b1) + a2.hypot(b2)) / 2.);
    let polar = |a: f64, b: f64| {
        (
            (scale * a).hypot(b),
            b.atan2(scale * a).to_degrees().rem_euclid(360.),
        )
    };
    let (c1, h1) = polar(a1, b1);
    let (c2, h2) = polar(a2, b2);
    let c = (c1 + c2) / 2.;
    let sum = h1 + h2;
    let diff = h2 - h1;
    let (dh, h) = if c1 * c2 == 0. {
        (0., sum)
    } else if diff.abs() <= 180. {
        (diff, sum / 2.)
    } else {
        (
            diff - 360_f64.copysign(diff),
            sum / 2. + if sum < 360. { 180. } else { -180. },
        )
    };
    let cos = |deg: f64| deg.to_radians().cos();
    let t = 1. - 0.17 * cos(h - 30.) + 0.24 * cos(2. * h) + 0.32 * cos(3. * h + 6.)
        - 0.20 * cos(4. * h - 63.);
    let offset = ((l1 + l2) / 2. - 50.).powi(2);
    let dl = (l2 - l1) / (1. + 0.015 * offset / (20. + offset).sqrt());
    let dc = (c2 - c1) / (1. + 0.045 * c);
    let hue = 2. * (c1 * c2).sqrt() * (dh / 2.).to_radians().sin() / (1. + 0.015 * c * t);
    let rotation = 60. * (-((h - 275.) / 25.).powi(2)).exp();
    (dl * dl + dc * dc + hue * hue - 2. * rc(c) * rotation.to_radians().sin() * dc * hue).sqrt()
}

#[test]
fn reference_vectors() {
    // Sharma, Wu and Dalal supplementary test pairs, including zero chroma.
    for (p, q, expected) in [
        ([50., 2.6772, -79.7751], [50., 0., -82.7485], 2.0425),
        ([50., 0., 0.], [50., -1., 2.], 2.3669),
        ([50., 2.49, -0.001], [50., -2.49, 0.0011], 7.2195),
    ] {
        assert!((de00(p, q) - expected).abs() < 0.00005);
        assert!((de00(q, p) - expected).abs() < 0.00005);
    }
    assert!(de76(lab(Rgb(255, 0, 0)), [53.2408, 80.0925, 67.2032]) < 0.0001);
    assert!((de76([0.; 3], [3., 4., 12.]) - 13.).abs() < 1e-10);
    assert!((wcag_contrast(Rgb(0, 0, 0), Rgb(255, 255, 255)) - 21.).abs() < 1e-10);
    assert!((wcag_contrast(Rgb(255, 0, 0), Rgb(255, 255, 255)) - 3.99848).abs() < 0.00001);
}

fn rgb(color: Option<Color>) -> Rgb {
    color
        .and_then(projected_rgb)
        .expect("projected RGB or xterm color")
}

fn themes() -> impl Iterator<Item = Theme> {
    PaletteName::ALL
        .into_iter()
        .flat_map(|name| [Tier::T3, Tier::T2].map(|tier| Theme::new(name, tier)))
}

#[test]
fn all_themes_color_role_invariants() {
    assert_eq!(rgb(Theme::default().danger().fg), Rgb(0xf0, 0x60, 0x7a));
    for t in themes() {
        let id = format!("{:?} {:?}", t.name, t.tier);
        let base = rgb(t.panel().bg);
        let modal = rgb(t.modal_surface().bg);
        let accent = rgb(t.accent().fg);
        let danger = rgb(t.danger().fg);
        let separate = |a, b| {
            let (x, y) = (lab(a), lab(b));
            assert!(
                de76(x, y) >= 25. && de00(x, y) >= 15.,
                "{id} {a:?} vs {b:?}: {} / {}",
                de76(x, y),
                de00(x, y)
            );
        };
        let readable = |a, b| {
            assert!(
                wcag_contrast(a, b) >= 4.5,
                "{id} {a:?} on {b:?}: {}",
                wcag_contrast(a, b)
            )
        };
        separate(accent, danger);
        assert_eq!(t.danger_border().fg, t.danger().fg);
        assert_eq!(t.danger_badge().bg, t.danger().fg);
        for bg in [base, modal] {
            readable(danger, bg);
            readable(rgb(t.muted_text().fg), bg);
        }
        readable(rgb(t.block3_tab().fg), base);
        let badge = rgb(t.ref_badge().fg);
        readable(badge, base);
        assert_ne!(badge, accent, "{id}");
        assert_ne!(badge, danger, "{id}");
        assert_ne!(badge, rgb(t.warning().fg), "{id}");
        readable(rgb(t.settings_tab().fg), base);
        assert_eq!(t.settings_tab().fg, t.cursor_inactive().fg);
        assert_eq!(t.cursor_active().bg, t.accent().fg);
        for style in [t.cursor_active(), t.cursor_inactive(), t.danger_badge()] {
            readable(rgb(style.fg), rgb(style.bg));
        }
        let slots = t.family_slots();
        for (i, &color) in slots.iter().enumerate() {
            assert!(!slots[..i].contains(&color), "{id} slot {i}");
            assert_eq!(color, t.family_slot(i + 8));
            if i < 7 {
                assert_eq!(color, t.graph_lane(i + 7));
            }
            let slot = rgb(Some(color));
            separate(slot, accent);
            separate(slot, danger);
            readable(slot, base);
        }
    }
}

#[test]
fn focus_and_severity_are_independent() {
    for t in themes() {
        assert_eq!(t.panel_border(true), t.accent());
        assert_eq!(t.panel_title(true), t.text().add_modifier(Modifier::BOLD));
        assert_eq!(t.panel_body(true), t.text());
        assert_eq!(t.panel_body(false), t.inactive_text());
        assert_eq!(t.button_default(), t.text());
        assert_eq!(t.button_danger(true), t.button_focused());
        assert_eq!(t.button_danger(false), t.status_danger());
        assert_eq!(t.button_focused(), t.cursor_active());
        for block in 1..=5 {
            assert_eq!(t.tab_block(block, true), t.cursor_active());
        }
        for style in [
            t.panel_title(false),
            t.button_disabled(),
            t.column_header(),
            t.key_label(),
            t.context_muted(),
            t.hint_bar(false),
        ] {
            assert_eq!(style, t.muted_text());
        }
        assert_eq!(t.hint_bar(true), t.context_primary());
        assert_eq!(t.status_info(), t.context_primary());
    }
}

#[test]
fn low_tier_codebook() {
    for name in PaletteName::ALL {
        let ansi = Theme::new(name, Tier::T1);
        assert_eq!(ansi.danger().fg, Some(Color::Red));
        assert_eq!(ansi.panel_border(false).fg, Some(Color::DarkGray));
        assert_eq!(ansi.tab_block(5, false).fg, Some(Color::Gray));
        assert_eq!(
            ansi.tab_block(3, false).fg,
            Some(if ansi.is_light() {
                Color::Blue
            } else {
                Color::LightBlue
            })
        );
        assert!(
            ansi.cursor_inactive()
                .add_modifier
                .contains(Modifier::UNDERLINED)
        );
        let mono = Theme::new(name, Tier::T0);
        assert!(
            mono.cursor_active()
                .add_modifier
                .contains(Modifier::REVERSED | Modifier::BOLD)
        );
        assert!(mono.cursor_inactive().add_modifier.is_empty());
        assert_eq!(mono.family_slots(), [Color::Reset; 8]);
    }
}

#[test]
fn print_all_themes_color_metrics_table() {
    let hex = |Rgb(r, g, b)| format!("#{r:02x}{g:02x}{b:02x}");
    println!(
        "| Palette | Tier | Accent | Danger | ΔE76 | ΔE00 | CR Base | CR Modal | Block3Tab | SettingsTab |"
    );
    println!("|---|---|---|---|---:|---:|---:|---:|---|---|");
    for t in themes() {
        let a = rgb(t.accent().fg);
        let d = rgb(t.danger().fg);
        println!(
            "| {:?} | {:?} | {} | {} | {:.2} | {:.2} | {:.2} | {:.2} | {} | {} |",
            t.name,
            t.tier,
            hex(a),
            hex(d),
            de76(lab(a), lab(d)),
            de00(lab(a), lab(d)),
            wcag_contrast(d, rgb(t.panel().bg)),
            wcag_contrast(d, rgb(t.modal_surface().bg)),
            hex(rgb(t.block3_tab().fg)),
            hex(rgb(t.settings_tab().fg))
        );
    }
}

fn diff_backgrounds(t: &Theme) -> [Color; 7] {
    [
        t.diff_added_bg(),
        t.diff_removed_bg(),
        t.diff_modified_bg(),
        t.diff_conflict_bg(),
        t.diff_word_added_bg(),
        t.diff_word_removed_bg(),
        t.diff_word_modified_bg(),
    ]
}

fn diff_signs(t: &Theme) -> [Style; 4] {
    [
        t.diff_added_sign(),
        t.diff_removed_sign(),
        t.diff_modified_sign(),
        t.diff_conflict_sign(),
    ]
}

fn diff_words(t: &Theme) -> [Style; 3] {
    [
        t.diff_word_added(),
        t.diff_word_removed(),
        t.diff_word_modified(),
    ]
}

#[test]
fn all_themes_diff_color_invariants() {
    let mut minima = [[21_f64; 3]; 2];
    for t in themes() {
        let id = format!("{:?} {:?}", t.name, t.tier);
        let accent = lab(rgb(t.accent().fg));
        let separate = |color| {
            let x = lab(color);
            assert!(
                de76(x, accent) >= 25. && de00(x, accent) >= 15.,
                "{id} {color:?} vs Accent: {} / {}",
                de76(x, accent),
                de00(x, accent)
            );
        };
        let backgrounds = diff_backgrounds(&t).map(|c| rgb(Some(c)));
        for bg in backgrounds {
            separate(bg);
            assert!(
                wcag_contrast(rgb(t.text().fg), bg) >= 4.5,
                "{id} text on {bg:?}"
            );
        }
        assert_eq!(t.diff_hunk_header().bg, Some(t.diff_hunk_header_bg()));
        assert!(
            wcag_contrast(rgb(t.text().fg), rgb(t.diff_hunk_header().bg)) >= 4.5,
            "{id} header"
        );
        for (sign, bg) in diff_signs(&t).into_iter().zip(backgrounds) {
            let fg = rgb(sign.fg);
            separate(fg);
            for surface in [rgb(t.panel().bg), bg] {
                assert!(
                    wcag_contrast(fg, surface) >= 4.5,
                    "{id} {fg:?} on {surface:?}"
                );
            }
        }
        let distance = de00(lab(rgb(t.diff_removed_sign().fg)), lab(rgb(t.danger().fg)));
        assert!(distance >= 10., "{id} deletion vs Danger: {distance}");
        for (word, bg) in diff_words(&t).into_iter().zip(&backgrounds[4..]) {
            assert_eq!(rgb(word.bg), *bg);
            assert_eq!(word.fg, None);
        }
        let tier_min = &mut minima[usize::from(t.tier == Tier::T2)];
        for syntax in [
            SyntaxTheme::FlatVibrant,
            SyntaxTheme::SuperVibrant,
            SyntaxTheme::Calm(t.name),
        ] {
            let theme = Theme::new_with_syntax(t.name, syntax, t.tier);
            for &token in SyntaxToken::ALL {
                let (group, floor) = match syntax {
                    SyntaxTheme::Calm(_) => (2, 3.),
                    _ if token == SyntaxToken::Comment => (1, 3.6),
                    _ => (0, 4.5),
                };
                let fg = rgb(theme.diff_syntax_style(token).fg);
                for bg in backgrounds {
                    let cr = wcag_contrast(fg, bg);
                    tier_min[group] = tier_min[group].min(cr);
                    assert!(
                        cr >= floor,
                        "{id} {syntax:?} {token:?} {fg:?} on {bg:?}: {cr}"
                    );
                }
            }
        }
    }
    println!("Minimum contrast T3/T2 (vibrant, comment, calm): {minima:?}");
    for name in PaletteName::ALL {
        for tier in [Tier::T1, Tier::T0] {
            let t = Theme::new(name, tier);
            assert_eq!(diff_backgrounds(&t), [Color::Reset; 7]);
            assert_eq!(t.diff_hunk_header_bg(), Color::Reset);
            let signs = diff_signs(&t);
            let words = diff_words(&t);
            for style in signs
                .into_iter()
                .chain(words)
                .chain([t.diff_hunk_header(), t.diff_fold()])
            {
                assert!(matches!(style.bg, None | Some(Color::Reset)));
                if tier == Tier::T0 {
                    assert!(matches!(style.fg, None | Some(Color::Reset)));
                }
            }
            for (i, word) in words.into_iter().enumerate() {
                assert!(!word.add_modifier.contains(Modifier::REVERSED));
                if tier == Tier::T1 {
                    let blue = if t.is_light() {
                        Color::Blue
                    } else {
                        Color::LightBlue
                    };
                    assert_eq!(word.fg, Some([Color::Green, Color::Red, blue][i]));
                    assert_eq!(word.fg, signs[i].fg);
                    assert!(word.add_modifier.contains(
                        Modifier::BOLD
                            | if i == 1 {
                                Modifier::CROSSED_OUT
                            } else {
                                Modifier::UNDERLINED
                            }
                    ));
                } else {
                    assert_eq!(
                        word.add_modifier,
                        if i == 1 {
                            Modifier::UNDERLINED
                        } else {
                            Modifier::BOLD
                        }
                    );
                }
            }
        }
    }
}

#[test]
fn print_diff_removed_metrics() {
    for t in themes() {
        let a = lab(rgb(t.accent().fg));
        let d = lab(rgb(t.danger().fg));
        let m = rgb(t.diff_removed_sign().fg);
        let l = lab(m);
        let Rgb(r, g, b) = m;
        println!(
            "METRIC {:?} {:?} #{r:02x}{g:02x}{b:02x} {:?} {:.3} {:.3} {:.3} {:.3} {:.3}",
            t.name,
            t.tier,
            t.diff_removed_sign().fg,
            de00(l, d),
            de76(l, a),
            de00(l, a),
            wcag_contrast(m, rgb(t.panel().bg)),
            wcag_contrast(m, rgb(Some(t.diff_removed_bg())))
        );
    }
}

#[test]
fn iris_contrast_all_palettes_and_tiers() {
    for name in PaletteName::ALL {
        for tier in [Tier::T0, Tier::T1, Tier::T2, Tier::T3] {
            let t = Theme::new(name, tier);
            let iris = t.color(Role::Iris);
            assert_eq!(t.tab_block(1, false).fg, Some(iris));
            if tier == Tier::T0 {
                assert_eq!(iris, Color::Reset);
                assert_eq!(t.color(Role::Base), Color::Reset);
                assert!(t.tab_block(1, true).add_modifier.contains(Modifier::BOLD));
                continue;
            }
            for other in [Role::Gold, Role::Foam, Role::Accent, Role::Rose] {
                assert_ne!(iris, t.color(other), "{name:?} {tier:?} {other:?}");
            }
            // Standard ANSI reference colors; terminal users can override them.
            let reference = |c| match c {
                Color::Black => Rgb(0, 0, 0),
                Color::White => Rgb(255, 255, 255),
                Color::Blue => Rgb(0, 0, 128),
                Color::LightCyan => Rgb(0, 255, 255),
                _ => rgb(Some(c)),
            };
            let ratio = wcag_contrast(reference(iris), reference(t.color(Role::Base)));
            eprintln!("iris {name:?} {tier:?} {ratio:.3}");
            assert!(ratio >= 4.5, "{name:?} {tier:?}: {ratio}");
        }
    }
}

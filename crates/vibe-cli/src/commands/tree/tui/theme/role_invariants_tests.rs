#![deny(unsafe_code)]

use super::syntax_contrast::contrast_ratio as wcag_contrast;
use super::*;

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
        for block in 1..=4 {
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
        assert_eq!(ansi.tab_block(4, false).fg, Some(Color::Gray));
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

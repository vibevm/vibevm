#![deny(unsafe_code)]

use super::*;

fn contrast_of(style: Style) -> f64 {
    wcag_contrast(rgb(style.fg), rgb(style.bg))
}

#[test]
fn sheet_and_chrome_contrast() {
    for t in themes() {
        let id = format!("{:?} {:?}", t.name, t.tier);
        let page = rgb(t.page().bg);
        let canvas = rgb(t.canvas().bg);
        let separation = de00(lab(page), lab(canvas));
        let trailing = t.trailing_space_style();
        let tint = de00(lab(page), lab(rgb(trailing.bg)));
        let text = contrast_of(t.editor_text_on(t.page()));
        let marker = wcag_contrast(rgb(t.page_mark().fg), page);
        let warning = wcag_contrast(rgb(t.bidi_warning_style().fg), page);
        let surfaces = [t.canvas(), t.ribbon_band(), t.ribbon_body()];
        let primary = surfaces.map(|s| contrast_of(t.editor_text_on(s)));
        let secondary = surfaces.map(|s| contrast_of(t.chrome_muted_on(s)));
        println!(
            "{id} separation={separation} text={text} primary={primary:?} secondary={secondary:?} marker={marker} warning={warning} trailing={} tint={tint}",
            contrast_of(trailing)
        );
        if t.tier == Tier::T3 {
            assert_eq!(page, t.role_rgb(Role::Base));
            assert!((6.0..=11.0).contains(&separation), "{id} {separation}");
            assert!(tint >= 6., "{id} {tint}");
        } else {
            assert_ne!(t.page().bg, t.canvas().bg);
            assert!(separation >= 5.9, "{id} {separation}");
        }
        assert!(text >= 7., "{id} {text}");
        assert!(marker >= 3., "{id} {marker}");
        assert!(warning >= 5.84, "{id} {warning}");
        assert_eq!(t.bidi_warning_style().fg, Some(t.warning_ink()));
        assert_ne!(trailing.fg, t.page_mark().fg);
        assert!(contrast_of(trailing) >= 4.5, "{id} {trailing:?}");
        for surface in surfaces {
            let muted = t.chrome_muted_on(surface);
            let subtext = surface.fg(t.color(Role::Subtext));
            let expected = if contrast_of(subtext) >= 4.5 {
                subtext
            } else {
                t.editor_text_on(surface)
            };
            assert_eq!(muted, expected, "{id}");
            assert!(contrast_of(muted) >= 4.5, "{id} {muted:?}");
            assert!(
                contrast_of(t.editor_text_on(surface)) >= 4.5,
                "{id} {surface:?}"
            );
        }
        assert_eq!(
            t.ribbon_group_label_style(),
            t.chrome_muted_on(t.ribbon_body())
        );
        assert_eq!(t.canvas_secondary_style(), t.chrome_muted_on(t.canvas()));
        assert_eq!(t.ribbon_active_tab_style().bg, t.ribbon_body().bg);
        assert_ne!(t.ribbon_toggled_style().bg, t.ribbon_body().bg);
        for style in [
            t.ribbon_active_tab_style(),
            t.ribbon_toggled_style(),
            t.ribbon_focused_style(),
            t.key_label_style(),
        ] {
            assert!(contrast_of(style) >= 4.5, "{id} {style:?}");
        }
        assert!(
            t.key_label_style()
                .add_modifier
                .contains(Modifier::REVERSED)
        );
    }
}

#[test]
fn syntax_contrast_on_indexed_page() {
    let mut checked = 0;
    for name in PaletteName::ALL {
        for &syntax in SyntaxTheme::ALL {
            let t = Theme::new_with_syntax(name, syntax, Tier::T2);
            for &token in SyntaxToken::ALL {
                let fg = t.page_syntax_style(token).fg;
                assert_ne!(fg, t.page().bg);
                let ratio = wcag_contrast(rgb(fg), rgb(t.page().bg));
                let floor = if syntax == SyntaxTheme::Calm(name) {
                    3.
                } else if token == SyntaxToken::Comment {
                    3.6
                } else {
                    4.5
                };
                assert!(ratio >= floor, "{name:?} {syntax:?} {token:?}: {ratio}");
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 1280);
}

#[test]
fn unfilled_ansi_and_monochrome_chrome() {
    let reversed = Style::new().add_modifier(Modifier::REVERSED);
    for name in PaletteName::ALL {
        for tier in [Tier::T0, Tier::T1] {
            let t = Theme::new(name, tier);
            for surface in [t.page(), t.canvas(), t.ribbon_band(), t.ribbon_body()] {
                assert_eq!(surface, Style::new());
            }
            for style in [
                t.editor_text_on(t.page()),
                t.ribbon_group_label_style(),
                t.canvas_secondary_style(),
                t.chrome_muted_on(t.ribbon_band()),
                t.page_mark(),
                t.bidi_warning_style(),
                t.trailing_space_style(),
                t.ribbon_active_tab_style(),
                t.ribbon_toggled_style(),
                t.ribbon_focused_style(),
                t.key_label_style(),
            ] {
                assert_eq!(style.bg, None);
                if tier == Tier::T0 {
                    assert_eq!(style.fg, None);
                }
            }
            assert!(
                t.key_label_style()
                    .add_modifier
                    .contains(Modifier::REVERSED)
            );
            assert_eq!(t.ribbon_toggled_style(), t.ribbon_active_tab_style());
            if tier == Tier::T0 {
                assert_eq!(t.ribbon_active_tab_style().add_modifier, Modifier::BOLD);
                assert_eq!(t.page_mark(), Style::new());
                for style in [
                    t.ribbon_focused_style(),
                    t.bidi_warning_style(),
                    t.trailing_space_style(),
                ] {
                    assert_eq!(style, reversed);
                }
            } else {
                assert_eq!(
                    t.ribbon_active_tab_style().add_modifier,
                    Modifier::BOLD | Modifier::UNDERLINED
                );
                assert_eq!(
                    t.ribbon_focused_style(),
                    Style::new()
                        .fg(t.color(Role::Accent))
                        .add_modifier(Modifier::UNDERLINED)
                );
                let yellow = Style::new().fg(Color::Yellow);
                assert_eq!(t.bidi_warning_style(), yellow.add_modifier(Modifier::BOLD));
                assert_eq!(
                    t.trailing_space_style(),
                    yellow.add_modifier(Modifier::UNDERLINED)
                );
            }
        }
    }
}

#[test]
fn change_lane_inks_on_page() {
    for tier in [Tier::T3, Tier::T2, Tier::T1, Tier::T0] {
        let mut minima = [f64::INFINITY; 6];
        for name in PaletteName::ALL {
            let t = Theme::new(name, tier);
            let inks = [1, 2, 3, 4, 5, 6].map(|slot| t.changelist_color(slot));
            assert_eq!(t.changelist_color(0), inks[0]);
            assert_eq!(t.changelist_color(255), inks[5]);
            let staging = [
                t.change_added_color(),
                t.change_modified_color(),
                t.change_deleted_color(),
            ];
            if tier == Tier::T1 {
                assert_eq!(staging, [Color::Green, Color::Blue, Color::Red]);
            }
            for (i, ink) in inks.into_iter().chain(staging).enumerate() {
                if tier == Tier::T0 {
                    assert_eq!(ink, Color::Reset);
                }
                if i < 6 {
                    if tier != Tier::T0 {
                        assert!(!inks[..i].contains(&ink));
                    }
                    for inactive in [false, true] {
                        let style = t.changelist_style(i as u8 + 1, inactive);
                        assert_eq!(style.fg, Some(ink));
                        assert!(
                            !style
                                .add_modifier
                                .intersects(Modifier::DIM | Modifier::REVERSED)
                        );
                        if tier >= Tier::T2 {
                            assert!(contrast_of(style) >= 3.0);
                        }
                    }
                }
                if tier >= Tier::T2 {
                    assert!(matches!(
                        (tier, ink),
                        (Tier::T3, Color::Rgb(..)) | (Tier::T2, Color::Indexed(_))
                    ));
                    let ratio = wcag_contrast(rgb(Some(ink)), rgb(t.page().bg));
                    assert!(ratio >= 3., "{name:?} {tier:?} {ink:?}: {ratio}");
                    if i < 6 {
                        minima[i] = minima[i].min(ratio);
                    }
                }
            }
        }
        if tier >= Tier::T2 {
            println!("{tier:?} changelist minima: {minima:?}");
        }
    }
}

#[test]
fn heading_hierarchy_uses_two_bold_accents_and_no_underline() {
    for tier in [Tier::T0, Tier::T1, Tier::T2, Tier::T3] {
        let t = Theme::new(PaletteName::Midnight, tier);
        for level in 1..=6 {
            let ink = Theme::heading_style(&t, level);
            let color = match level {
                1 | 2 => t.color(Role::Accent),
                3 => t.editor_text_fg(),
                _ => t.color(Role::Subtext),
            };
            assert_eq!(ink.fg, (tier != Tier::T0).then_some(color));
            assert_eq!(ink.add_modifier.contains(Modifier::BOLD), level <= 4);
            assert!(!ink.add_modifier.contains(Modifier::UNDERLINED));
        }
    }
}

#[test]
fn monochrome_keytips_not_marks_are_reversed() {
    let t = Theme::new(PaletteName::Midnight, Tier::T0);
    for style in [t.key_label_style(), t.key_label_muted_style()] {
        assert!(style.add_modifier.contains(Modifier::REVERSED));
    }
    assert!(!t.page_mark().add_modifier.contains(Modifier::REVERSED));
    assert!(
        Theme::heading_style(&t, 4)
            .add_modifier
            .contains(Modifier::BOLD)
    );
}

#[test]
fn blame_age_separation_and_contrast() {
    let mut pairs = 0;
    let mut cells = 0;
    for name in PaletteName::ALL {
        for tier in [Tier::T0, Tier::T1, Tier::T2, Tier::T3] {
            let t = Theme::new(name, tier);
            let age = |i| t.blame_age_style(i, t.canvas());
            assert_eq!(age(0), age(1));
            assert_eq!(age(255), age(5));
            let ages = [1, 2, 3, 4, 5].map(age);
            let local = t.blame_uncommitted_style(t.canvas());
            assert_eq!(local, t.blame_uncommitted_style(t.page()));
            for i in 1..=5 {
                assert_eq!(age(i), t.blame_age_style(i, t.page()));
            }
            for style in ages.into_iter().chain([local]) {
                assert!(!style.add_modifier.contains(Modifier::DIM));
                if tier == Tier::T0 {
                    assert_eq!(style, Style::new());
                }
                if tier < Tier::T2 {
                    assert_eq!(style.bg, None);
                    continue;
                }
                assert_eq!(style.fg, ages[0].fg);
                let ratio = contrast_of(style);
                assert!(ratio >= 4.5, "{name:?} {tier:?} {style:?}: {ratio}");
                cells += 1;
            }
            if tier >= Tier::T2 {
                let bg = |style: Style| lab(rgb(style.bg));
                for pair in ages.windows(2) {
                    let distance = de00(bg(pair[0]), bg(pair[1]));
                    assert!(distance >= 5., "{name:?} {tier:?} {pair:?}: {distance}");
                    pairs += 1;
                }
                for style in ages {
                    assert!(de00(bg(style), bg(local)) >= 5.);
                }
            }
        }
    }
    assert_eq!((pairs, cells), (64, 96));
}

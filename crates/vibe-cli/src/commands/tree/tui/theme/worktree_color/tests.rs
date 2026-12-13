//! Eight shipped palettes, across each supported terminal projection.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-037#palette-tokens");

use super::*;
use crate::commands::tree::tui::theme::PaletteName::{self, *};

const PALETTES: [PaletteName; 8] = [
    RosePine,
    Mocha,
    Macchiato,
    Frappe,
    Latte,
    MisanthropicDark,
    MisanthropicLight,
    Midnight,
];

#[test]
fn vfs2_all_eight_palettes_four_tiers_vibe_orange_rainbow_shades_contrast_and_ascii_tier0() {
    let policy = WorktreeColorPolicy {
        color_heuristic: true,
        monochrome_role: MonochromeRole::Accent,
    };
    for (name, base) in PALETTES.into_iter().zip([
        0x191724, 0x1e1e2e, 0x24273a, 0x303446, 0xeff1f5, 0x141413, 0xfaf9f5, 0x000087,
    ]) {
        for tier in [Tier::T0, Tier::T1, Tier::T2, Tier::T3] {
            let theme = Theme::new(name, tier);
            let p = &theme.palette;
            assert_eq!(p.role(Role::Base), Rgb::hex(base));
            assert_eq!(p.role(Role::Selection), p.role(Role::Accent));
            assert_eq!(p.role(Role::VibeOrange), p.rainbow()[1]);
            assert_eq!(
                theme.color(Role::VibeOrange),
                super::super::project_color(p.rainbow()[1], Role::VibeOrange, tier, p.is_light())
            );
            let g = theme.glyphs();
            let glyphs = [g.vibe_folder, g.wt_stripe, g.wt_branch, g.wt_primary];
            if tier == Tier::T0 {
                assert!(glyphs.iter().all(|s| s.is_ascii()));
                assert_eq!(glyphs, ["V", "|", "Y", "*"]);
            } else {
                assert_eq!(glyphs, ["◧", "▎", "⎇", "★"]);
            }
            for slot in 0..8 {
                let fg = |slot, step| theme.worktree_accent(slot, step, &policy).fg;
                let seed = p.rainbow()[slot as usize];
                assert_eq!(fg(slot, 1), fg(slot + 8, 1));
                assert_eq!(fg(slot, 4), fg(slot, u8::MAX));
                match tier {
                    Tier::T0 => assert_eq!(fg(slot, 2), Some(Color::Reset)),
                    Tier::T1 => {
                        assert_eq!(fg(slot, 2), Some(ansi_slots(p.is_light())[slot as usize]))
                    }
                    Tier::T2 => assert_eq!(fg(slot, 0), Some(quantize_256(seed))),
                    Tier::T3 => {
                        assert_eq!(fg(slot, 0), Some(Color::Rgb(seed.0, seed.1, seed.2)));
                        let mut last = oklab(seed)[0];
                        for step in 1..=4 {
                            let Some(Color::Rgb(r, g, b)) = fg(slot, step) else {
                                panic!("expected RGB")
                            };
                            let rgb = Rgb(r, g, b);
                            let l = oklab(rgb)[0];
                            assert!(if p.is_light() { l < last } else { l > last });
                            assert!(contrast(rgb, p.role(Role::Base)) >= 4.5);
                            last = l;
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn vfs2_monochrome_policy_uses_selected_semantic_role() {
    for name in PALETTES {
        for tier in [Tier::T0, Tier::T1, Tier::T2, Tier::T3] {
            let theme = Theme::new(name, tier);
            for (monochrome_role, role) in [
                (MonochromeRole::Accent, Role::Accent),
                (MonochromeRole::VibeOrange, Role::VibeOrange),
                (MonochromeRole::Love, Role::Love),
                (MonochromeRole::Gold, Role::Gold),
                (MonochromeRole::Foam, Role::Foam),
                (MonochromeRole::Rose, Role::Rose),
            ] {
                let policy = WorktreeColorPolicy {
                    color_heuristic: false,
                    monochrome_role,
                };
                assert_eq!(
                    theme.worktree_accent(7, 3, &policy).fg,
                    Some(theme.color(role))
                );
            }
        }
    }
}

#[test]
fn tile_fill_meets_wcag_aa_across_all_palettes_and_tiers() {
    for name in PALETTES {
        for tier in [Tier::T0, Tier::T1, Tier::T2, Tier::T3] {
            let theme = Theme::new(name, tier);
            let text = projected_rgb(theme.color(Role::Text), theme.palette.role(Role::Text));
            for color_heuristic in [true, false] {
                let policy = WorktreeColorPolicy {
                    color_heuristic,
                    monochrome_role: MonochromeRole::Accent,
                };
                for slot in 0..8 {
                    for step in 0..=4 {
                        for selected in [false, true] {
                            let fill = theme.worktree_tile_fill(slot, step, selected, &policy);
                            if matches!(tier, Tier::T0 | Tier::T1) {
                                assert_eq!(fill, None);
                            } else {
                                let rgb = projected_rgb(fill.unwrap(), text);
                                assert!(
                                    contrast(rgb, text) >= 4.5,
                                    "{name:?} {tier:?} {slot} {step} {selected} {color_heuristic}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}

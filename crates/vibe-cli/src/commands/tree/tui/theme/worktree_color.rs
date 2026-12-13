//! Stable family colors and a bounded child shade ramp in OKLCH.

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-037#palette-tokens");

use super::super::settings::ui_prefs::{MonochromeRole, WorktreePrefs};
use super::{Color, Rgb, Role, Style, Theme, Tier, tier::quantize_256};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorktreeColorPolicy {
    pub color_heuristic: bool,
    pub monochrome_role: MonochromeRole,
}

impl From<WorktreePrefs> for WorktreeColorPolicy {
    fn from(prefs: WorktreePrefs) -> Self {
        Self {
            color_heuristic: prefs.color_heuristic,
            monochrome_role: prefs.monochrome_role,
        }
    }
}

fn projected_rgb(c: Color, fallback: Rgb) -> Rgb {
    match c {
        Color::Rgb(r, g, b) => Rgb(r, g, b),
        Color::Indexed(i) if i >= 16 => super::tier::indexed_rgb(i),
        _ => fallback,
    }
}

impl Theme {
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES"
    )]
    pub fn worktree_tile_fill(
        &self,
        slot: u64,
        child_step: u8,
        selected: bool,
        policy: &WorktreeColorPolicy,
    ) -> Option<Color> {
        if matches!(self.tier, Tier::T0 | Tier::T1) {
            return None;
        }
        let base = self.palette.role(Role::Base);
        let raw_text = self.palette.role(Role::Text);
        let proj_text = projected_rgb(self.color(Role::Text), raw_text);
        let seed = if !policy.color_heuristic {
            self.palette.role(policy.monochrome_role.into())
        } else {
            shade(
                self.palette.rainbow()[(slot % 8) as usize],
                base,
                self.is_light(),
                child_step,
            )
        };
        let [lb, ab, bb] = oklab(base);
        let [ls, as_, bs] = oklab(seed);
        let max_t = if selected { 0.24 } else { 0.14 };
        for step in 0..=100u8 {
            let t = max_t * (1.0 - f64::from(step) / 100.0);
            let candidate = in_gamut(
                (lb + t * (ls - lb)).clamp(0.0, 1.0),
                ab + t * (as_ - ab),
                bb + t * (bs - bb),
            );
            let projected_color = if self.tier == Tier::T2 {
                quantize_256(candidate)
            } else {
                Color::Rgb(candidate.0, candidate.1, candidate.2)
            };
            if contrast(projected_rgb(projected_color, candidate), proj_text) >= 4.5 {
                return Some(projected_color);
            }
        }
        Some(self.color(Role::Base))
    }

    #[must_use]
    #[cfg_attr(
        not(test),
        allow(dead_code, reason = "Files and Worktrees rendering entry point")
    )]
    pub fn worktree_accent(
        &self,
        slot: u64,
        child_step: u8,
        policy: &WorktreeColorPolicy,
    ) -> Style {
        let slot = (slot % 8) as usize;
        let color = if !policy.color_heuristic {
            self.color(policy.monochrome_role.into())
        } else {
            match self.tier {
                Tier::T0 => Color::Reset,
                Tier::T1 => ansi_slots(self.is_light())[slot],
                Tier::T2 | Tier::T3 => {
                    let rgb = shade(
                        self.palette.rainbow()[slot],
                        self.palette.role(Role::Base),
                        self.is_light(),
                        child_step,
                    );
                    if self.tier == Tier::T2 {
                        quantize_256(rgb)
                    } else {
                        Color::Rgb(rgb.0, rgb.1, rgb.2)
                    }
                }
            }
        };
        Style::default().fg(color)
    }
}

fn ansi_slots(light: bool) -> [Color; 8] {
    use Color::*;
    if light {
        [Red, Yellow, Green, Cyan, Blue, DarkGray, Magenta, LightRed]
    } else {
        [
            LightRed,
            LightYellow,
            LightGreen,
            Green,
            LightCyan,
            LightBlue,
            LightMagenta,
            Magenta,
        ]
    }
}

fn linear(rgb: Rgb) -> [f64; 3] {
    [rgb.0, rgb.1, rgb.2].map(|v| {
        let v = f64::from(v) / 255.;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    })
}

fn contrast(a: Rgb, b: Rgb) -> f64 {
    let luminance = |rgb| {
        let [r, g, b] = linear(rgb);
        0.2126 * r + 0.7152 * g + 0.0722 * b
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn oklab(rgb: Rgb) -> [f64; 3] {
    let [r, g, b] = linear(rgb);
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    [
        0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
    ]
}

/// Scale (a,b) together: this scales OKLCH chroma at fixed hue without a
/// polar round trip. Reduce chroma first, rather than clipping RGB channels.
fn in_gamut(lightness: f64, a: f64, b: f64) -> Rgb {
    let channels = |c: f64| {
        let l = (lightness + c * (0.3963377774 * a + 0.2158037573 * b)).powi(3);
        let m = (lightness - c * (0.1055613458 * a + 0.0638541728 * b)).powi(3);
        let s = (lightness - c * (0.0894841775 * a + 1.291485548 * b)).powi(3);
        [
            4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
            -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
            -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
        ]
    };
    let fits = |rgb: [f64; 3]| rgb.into_iter().all(|v| (0.0..=1.0).contains(&v));
    let mut scale = 1.;
    if !fits(channels(scale)) {
        let mut hi = 1.;
        scale = 0.;
        for _ in 0..12 {
            let mid = (hi + scale) / 2.;
            if fits(channels(mid)) {
                scale = mid
            } else {
                hi = mid
            }
        }
    }
    let [r, g, b] = channels(scale).map(|v| {
        let v = if v <= 0.0031308 {
            12.92 * v
        } else {
            1.055 * v.powf(1. / 2.4) - 0.055
        };
        (255. * v.clamp(0., 1.)).round() as u8
    });
    Rgb(r, g, b)
}

fn shade(seed: Rgb, base: Rgb, light: bool, step: u8) -> Rgb {
    if step == 0 && contrast(seed, base) >= 4.5 {
        return seed;
    }
    let [l, a, b] = oklab(seed);
    let steps = f64::from(step.min(4));
    let sign = if light { -1. } else { 1. };
    let mut l = (l + sign * steps * 0.022).clamp(0., 1.);
    let c = 1. - steps * 0.06;
    loop {
        let rgb = in_gamut(l, a * c, b * c);
        let next = (l + sign * 0.025).clamp(0., 1.);
        if contrast(rgb, base) >= 4.5 || l == next {
            return rgb;
        }
        l = next;
    }
}

#[cfg(test)]
mod tests;

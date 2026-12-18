//! Contrast correction and constrained syntax-only xterm projection.

use ratatui_core::style::Color;

use super::{Rgb, SyntaxToken, tier};

fn linear(Rgb(r, g, b): Rgb) -> [f64; 3] {
    [r, g, b].map(|c| {
        let v = f64::from(c) / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    })
}

pub(super) fn contrast_ratio(fg: Rgb, bg: Rgb) -> f64 {
    let luminance = |rgb| {
        let [r, g, b] = linear(rgb);
        0.2126 * r + 0.7152 * g + 0.0722 * b
    };
    let (a, b) = (luminance(fg), luminance(bg));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn oklch(rgb: Rgb) -> (f64, f64, f64) {
    let [r, g, b] = linear(rgb);
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459945 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    let lightness = 0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s;
    let a = 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s;
    let b = 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s;
    (lightness, a.hypot(b), b.atan2(a))
}

fn srgb(channel: f64) -> u8 {
    let v = channel.clamp(0.0, 1.0);
    let encoded = if v <= 0.0031308 {
        12.92 * v
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    };
    (255.0 * encoded).round_ties_even() as u8
}

fn gamut_map(lightness: f64, mut chroma: f64, hue: f64) -> Rgb {
    let (sin, cos) = hue.sin_cos();
    loop {
        let (a, b) = (chroma * cos, chroma * sin);
        let l = (lightness + 0.3963377774 * a + 0.2158037573 * b).powi(3);
        let m = (lightness - 0.1055613458 * a - 0.0638541728 * b).powi(3);
        let s = (lightness - 0.0894841775 * a - 1.2914855480 * b).powi(3);
        let channels = [
            4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
            -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
            -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s,
        ];
        if chroma == 0.0 || channels.iter().all(|v| (-0.0001..=1.0001).contains(v)) {
            let [r, g, b] = channels.map(srgb);
            return Rgb(r, g, b);
        }
        chroma = (chroma - 0.002).max(0.0);
    }
}

pub(super) fn clamp(fg: Rgb, bg: Rgb, light: bool, floor: f64) -> Rgb {
    if contrast_ratio(fg, bg) >= floor {
        return fg;
    }
    let (mut l, c, h) = oklch(fg);
    loop {
        l = (l + if light { -0.01 } else { 0.01 }).clamp(0.0, 1.0);
        let candidate = gamut_map(l, c, h);
        if contrast_ratio(candidate, bg) >= floor || l == 0.0 || l == 1.0 {
            return candidate;
        }
    }
}

pub(super) fn project_256(colors: [Rgb; 16], bg: Rgb, floors: [f64; 16]) -> [Color; 16] {
    use SyntaxToken::*;
    const PRIORITY: [SyntaxToken; 16] = [
        Keyword,
        Type,
        Function,
        String,
        Number,
        Attribute,
        Escape,
        Link,
        Method,
        Operator,
        Punctuation,
        Variable,
        Constant,
        Tag,
        Heading,
        Comment,
    ];
    let Color::Indexed(bg_idx) = tier::quantize_256(bg) else {
        unreachable!()
    };
    let bg = tier::indexed_rgb(bg_idx);
    let ratios: [f64; 240] =
        std::array::from_fn(|i| contrast_ratio(tier::indexed_rgb(i as u8 + 16), bg));
    static CANDIDATES: std::sync::LazyLock<[(f64, f64, f64); 240]> =
        std::sync::LazyLock::new(|| {
            std::array::from_fn(|i| oklch(tier::indexed_rgb(i as u8 + 16)))
        });
    let mut used = [false; 256];
    let mut result = [Color::Reset; 16];
    for (pos, token) in PRIORITY.iter().enumerate() {
        let i = token.index();
        // Comment comes last, so aliases always inherit the stricter floor.
        if let Some(alias) = PRIORITY[..pos]
            .iter()
            .find(|t| colors[t.index()] == colors[i])
        {
            result[i] = result[alias.index()];
            continue;
        }
        let (l, c, h) = oklch(colors[i]);
        let index = (16u8..=255)
            .filter(|&idx| !used[idx as usize] && ratios[idx as usize - 16] >= floors[i])
            .min_by_key(|&idx| {
                let (cl, cc, ch) = CANDIDATES[idx as usize - 16];
                let dl = (l - cl).abs();
                let dc = (c - cc).abs();
                let dh = (h - ch).abs();
                let fallback = c >= 0.04 && (idx >= 232 || cc < 0.045);
                let score = if c < 0.04 || fallback {
                    // Squared OKLab distance in polar coordinates: hue is unreliable near gray.
                    dl * dl + dc * dc + 2.0 * c * cc * (1.0 - dh.cos())
                } else {
                    // Hue in radians dominates; losing chroma costs more than gaining it.
                    dh.min(std::f64::consts::TAU - dh) + dc + (c - cc).max(0.0) + dl
                };
                // Nonnegative finite scores sort numerically by their IEEE bits.
                (fallback, score.to_bits(), idx)
            })
            .expect("each supported surface has at least 16 contrasting xterm colors");
        used[index as usize] = true;
        result[i] = Color::Indexed(index);
    }
    result
}

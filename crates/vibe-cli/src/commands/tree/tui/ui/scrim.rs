#![deny(unsafe_code)]
//! Variant B: desaturate the backdrop and blend it toward the palette base.
use std::{
    cell::RefCell,
    hash::{Hash, Hasher},
};

use ratatui_core::{
    buffer::{Buffer, Cell},
    layout::Rect,
    style::{Color, Modifier, Style},
};

use crate::commands::tree::tui::theme::{Rgb, Role, Theme, Tier, tier};

fn resolve(color: Color, reset: Rgb) -> Rgb {
    tier::indexed_rgb(match color {
        Color::Reset => return reset,
        Color::Rgb(r, g, b) => return Rgb(r, g, b),
        Color::Indexed(i) => i,
        Color::Black => 0,
        Color::Red => 1,
        Color::Green => 2,
        Color::Yellow => 3,
        Color::Blue => 4,
        Color::Magenta => 5,
        Color::Cyan => 6,
        Color::Gray => 7,
        Color::DarkGray => 8,
        Color::LightRed => 9,
        Color::LightGreen => 10,
        Color::LightYellow => 11,
        Color::LightBlue => 12,
        Color::LightMagenta => 13,
        Color::LightCyan => 14,
        Color::White => 15,
    })
}

/// Keep inverse badges readable and retain semantic hues on inactive content.
/// Unlike a modal scrim, the underlying panel fills stay visible.
pub(crate) fn dim_ink(area: Rect, buf: &mut Buffer, theme: &Theme) {
    let Some(Color::Rgb(r, g, b)) = theme.base().bg else {
        buf.set_style(area, Style::default().add_modifier(Modifier::DIM));
        return;
    };
    let blend = |v, base| ((u16::from(v) * 2 + u16::from(base)) / 3) as u8;
    let text = resolve(theme.color(Role::Text), Rgb(r, g, b));
    for pos in area.intersection(buf.area).positions() {
        let cell = &mut buf[pos];
        let Rgb(x, y, z) = resolve(cell.fg, text);
        // Base on an accent is already the darkest ink on a dark palette
        // (or the lightest on a light palette). Blending preserves it.
        cell.fg = Color::Rgb(blend(x, r), blend(y, g), blend(z, b));
        cell.modifier.remove(Modifier::DIM);
    }
}

fn luma(Rgb(r, g, b): Rgb) -> f64 {
    0.2126 * f64::from(r) + 0.7152 * f64::from(g) + 0.0722 * f64::from(b)
}

fn snap24(v: u8) -> u8 {
    ((u16::from(v) + 12) / 24 * 24).min(240) as u8
}

// Group backdrop text and metadata so adjacent roles can share one pen.
fn fg_band(v: u8) -> u8 {
    match v {
        0..=55 => 32,
        56..=144 => 80,
        145..=216 => 168,
        _ => 224,
    }
}

fn shade(rgb: Rgb, base: Rgb, tier: Tier, is_fg: bool) -> Color {
    // Preserve clean Base blanks and the contrast of inverse Base pill text.
    if tier == Tier::T3 && rgb == base {
        return Color::Rgb(base.0, base.1, base.2);
    }
    let v = (0.45 * luma(rgb) + 0.55 * luma(base))
        .round()
        .clamp(0.0, 255.0) as u8;
    if tier == Tier::T2 {
        tier::quantize_gray_256(v)
    } else {
        let s = if is_fg { fg_band(v) } else { snap24(v) };
        Color::Rgb(s, s, s)
    }
}

struct Fnv1a(u64);

impl Hasher for Fnv1a {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x100000001b3);
        }
    }
}

fn blank_fg_invisible(cell: &Cell) -> bool {
    cell.symbol() == " "
        && !cell
            .modifier
            .intersects(Modifier::REVERSED | Modifier::UNDERLINED | Modifier::CROSSED_OUT)
}

fn fingerprint(area: Rect, buf: &Buffer, theme: &Theme) -> u64 {
    let mut hash = Fnv1a(0xcbf29ce484222325);
    (area, theme.palette_name(), theme.tier()).hash(&mut hash);
    for pos in area.positions() {
        let cell = &buf[pos];
        (
            cell.fg,
            cell.bg,
            cell.modifier.contains(Modifier::DIM),
            blank_fg_invisible(cell),
        )
            .hash(&mut hash);
    }
    hash.finish()
}

// Printing up to eight spaces with the current pen matches or beats a typical 8–9 byte MoveTo.
fn bridge_short_gaps(area: Rect, buf: &Buffer, colors: &mut [(Color, Color)]) {
    let w = usize::from(area.width);
    for row_idx in 0..usize::from(area.height) {
        let row = &mut colors[row_idx * w..(row_idx + 1) * w];
        let mut start = 0;
        let mut eligible = false;
        for col in 0..w {
            let cell = &buf[(area.x + col as u16, area.y + row_idx as u16)];
            let (fg, bg) = row[col];
            if fg != cell.fg || bg != cell.bg || cell.modifier.contains(Modifier::DIM) {
                // Only a second dirty cell closes a gap; never paint row margins.
                if eligible && (1..=8).contains(&(col - start)) {
                    let left_fg = row[start - 1].0;
                    for pair in &mut row[start..col] {
                        pair.0 = left_fg;
                    }
                }
                start = col + 1;
                eligible = true;
            } else if eligible {
                eligible = bg == row[start - 1].1 && blank_fg_invisible(cell);
            }
        }
    }
}

struct Entry {
    key: u64,
    colors: Vec<(Color, Color)>,
}

impl Entry {
    fn build(key: u64, area: Rect, buf: &Buffer, theme: &Theme) -> Self {
        let base = theme.role_rgb(Role::Base);
        let text = theme.role_rgb(Role::Text);
        let tier = theme.tier();
        let colors = if tier == Tier::T1 {
            let pair = if theme.is_light() {
                (Color::Gray, Color::White)
            } else {
                (Color::DarkGray, Color::Black)
            };
            area.positions()
                .map(|pos| {
                    let cell = &buf[pos];
                    if cell.bg == Color::Reset && blank_fg_invisible(cell) {
                        (cell.fg, cell.bg)
                    } else {
                        pair
                    }
                })
                .collect()
        } else {
            let mut pen_fg: Option<Color> = None;
            let mut colors: Vec<_> = area
                .positions()
                .map(|pos| {
                    let cell = &buf[pos];
                    let bg = if cell.bg == Color::Reset {
                        Color::Reset
                    } else {
                        shade(resolve(cell.bg, base), base, tier, false)
                    };
                    let shade_fg = || shade(resolve(cell.fg, text), base, tier, true);
                    let fg = if blank_fg_invisible(cell) {
                        // Clean spaces emit nothing; dirty ones can reuse the active pen.
                        if bg == cell.bg && !cell.modifier.contains(Modifier::DIM) {
                            cell.fg
                        } else {
                            *pen_fg.get_or_insert_with(shade_fg)
                        }
                    } else {
                        let shaded = shade_fg();
                        pen_fg = Some(shaded);
                        shaded
                    };
                    (fg, bg)
                })
                .collect();
            bridge_short_gaps(area, buf, &mut colors);
            colors
        };
        Self { key, colors }
    }
}

/// Most recently used grid first. The exclusion is a write mask, not part of
/// the key: moving a modal can reveal any cell of the original backdrop.
#[derive(Default)]
pub(crate) struct ScrimCache {
    entries: Vec<Entry>,
}

impl ScrimCache {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn clear(&mut self) {
        self.entries.clear();
    }

    pub(crate) fn apply(
        &mut self,
        area: Rect,
        exclude: Rect,
        buf: &mut Buffer,
        theme: &Theme,
    ) -> bool {
        if theme.tier() == Tier::T0 {
            return false;
        }
        let area = area.intersection(buf.area);
        let key = fingerprint(area, buf, theme);
        let found = self.entries.iter().position(|entry| entry.key == key);
        if let Some(i) = found {
            self.entries[..=i].rotate_right(1);
        } else {
            if self.entries.len() == 4 {
                self.entries.pop();
            }
            self.entries.insert(0, Entry::build(key, area, buf, theme));
        }
        for (pos, &pair) in area.positions().zip(&self.entries[0].colors) {
            if !exclude.contains(pos) {
                let cell = &mut buf[pos];
                (cell.fg, cell.bg) = pair;
                cell.modifier.remove(Modifier::DIM);
            }
        }
        found.is_some()
    }
}

thread_local! {
    static CACHE: RefCell<ScrimCache> = RefCell::new(ScrimCache::new());
}

pub(crate) fn apply_scrim_cached(
    area: Rect,
    exclude: Rect,
    buf: &mut Buffer,
    theme: &Theme,
) -> bool {
    CACHE.with(|cache| cache.borrow_mut().apply(area, exclude, buf, theme))
}

#[cfg(test)]
mod scrim_tests {
    use super::*;
    use crate::commands::tree::tui::theme::PaletteName;

    #[test]
    fn four_slots_evict_least_recently_used() {
        let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
        let area = Rect::new(1, 2, 1, 1);
        let mut cache = ScrimCache::new();
        let draw = |cache: &mut ScrimCache, i| {
            let mut buf = Buffer::empty(area);
            buf[(1, 2)].fg = Color::Indexed(i);
            cache.apply(area, Rect::default(), &mut buf, &theme)
        };
        for i in 0..4 {
            assert!(!draw(&mut cache, i));
        }
        assert!(draw(&mut cache, 0));
        assert!(!draw(&mut cache, 4));
        assert!(draw(&mut cache, 0));
        assert!(!draw(&mut cache, 1));
        cache.clear();
        assert!(!draw(&mut cache, 1));
    }

    #[test]
    fn moving_exclusion_on_hit_preserves_only_unscrimmed_dim() {
        let area = Rect::new(3, 5, 2, 1);
        let mut seed = Buffer::empty(area);
        for pos in area.positions() {
            seed[pos].set_symbol("x");
            seed[pos].modifier = Modifier::DIM | Modifier::BOLD;
        }
        let mut cache = ScrimCache::new();
        for tier in [Tier::T0, Tier::T1, Tier::T2, Tier::T3] {
            let theme = Theme::new(PaletteName::MisanthropicLight, tier);
            for x in [3, 4] {
                let mut buf = seed.clone();
                let hit = cache.apply(area, Rect::new(x, 5, 1, 1), &mut buf, &theme);
                assert_eq!(hit, x == 4 && tier != Tier::T0);
                assert_eq!(buf[(x, 5)], seed[(x, 5)]);
                if tier == Tier::T0 {
                    assert_eq!(buf, seed);
                } else {
                    let cell = &buf[(7 - x, 5)];
                    assert_eq!(cell.modifier, Modifier::BOLD);
                    assert_ne!(cell.fg, Color::Reset);
                    if tier == Tier::T1 {
                        assert_eq!((cell.fg, cell.bg), (Color::Gray, Color::White));
                    }
                }
            }
        }
    }
}

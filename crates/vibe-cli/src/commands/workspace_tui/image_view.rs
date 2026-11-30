//! Pure, bounded terminal-cell image projection.
use crate::commands::tree::tui::theme::{Role, Theme};
use ratatui_core::{
    buffer::Buffer,
    layout::{Position, Rect},
    style::Color,
};
use vibe_registry::spot::wire::PreviewRgba;

pub(super) fn draw(area: Rect, img: &PreviewRgba, theme: &Theme, buf: &mut Buffer) {
    if area.width == 0 || area.height == 0 || img.width == 0 || img.height == 0 {
        return;
    }
    let Some(required) = (img.width as usize)
        .checked_mul(img.height as usize)
        .and_then(|n| n.checked_mul(4))
    else {
        return;
    };
    if img.pixels.len() < required {
        return;
    }
    let caption = format!("{} · {}×{}", img.format, img.orig_width, img.orig_height);
    let available = area.height.saturating_sub(1);
    if available > 0 {
        let maxw = u32::from(area.width);
        let maxh = u32::from(available) * 2;
        let (w, h) =
            if u64::from(maxw) * u64::from(img.height) <= u64::from(maxh) * u64::from(img.width) {
                (
                    maxw,
                    (u64::from(maxw) * u64::from(img.height) / u64::from(img.width)).max(1) as u32,
                )
            } else {
                (
                    (u64::from(maxh) * u64::from(img.width) / u64::from(img.height)).max(1) as u32,
                    maxh,
                )
            };
        let cells = h.div_ceil(2);
        let x0 = area.x + (area.width - w as u16) / 2;
        let y0 = area.y + (available - cells as u16) / 2;
        let base = match theme.color(Role::Base) {
            Color::Rgb(r, g, b) => [r, g, b],
            Color::Indexed(i) if (16..=231).contains(&i) => {
                let n = i - 16;
                let ramp = [0, 95, 135, 175, 215, 255];
                [
                    ramp[(n / 36) as usize],
                    ramp[((n / 6) % 6) as usize],
                    ramp[(n % 6) as usize],
                ]
            }
            Color::White => [255; 3],
            _ => [0; 3],
        };
        let sample = |x: u32, y: u32| -> [u8; 3] {
            let px = x * img.width / w;
            let py = y.min(h - 1) * img.height / h;
            let i = ((py as usize * img.width as usize) + px as usize) * 4;
            let a = u32::from(img.pixels[i + 3]);
            std::array::from_fn(|c| {
                ((u32::from(img.pixels[i + c]) * a + u32::from(base[c]) * (255 - a)) / 255) as u8
            })
        };
        let color = |rgb: [u8; 3]| match theme.color(Role::Base) {
            Color::Rgb(..) => Color::Rgb(rgb[0], rgb[1], rgb[2]),
            _ => {
                let ramp = [0i16, 95, 135, 175, 215, 255];
                let near = |c: u8| {
                    ramp.iter()
                        .enumerate()
                        .min_by_key(|(_, v)| (i16::from(c) - **v).abs())
                        .map_or(0, |(i, _)| i as u8)
                };
                Color::Indexed(16 + 36 * near(rgb[0]) + 6 * near(rgb[1]) + near(rgb[2]))
            }
        };
        let rich = matches!(theme.color(Role::Base), Color::Rgb(..) | Color::Indexed(_));
        for y in 0..cells {
            for x in 0..w {
                let top = sample(x, y * 2);
                let bottom = sample(x, y * 2 + 1);
                let cell = &mut buf[Position::new(x0 + x as u16, y0 + y as u16)];
                if rich {
                    cell.set_symbol("▀")
                        .set_fg(color(top))
                        .set_bg(color(bottom));
                } else {
                    let lum = (u32::from(top[0]) * 299
                        + u32::from(top[1]) * 587
                        + u32::from(top[2]) * 114)
                        / 1000;
                    let shades = [" ", "░", "▒", "▓", "█"];
                    cell.set_symbol(shades[(lum as usize * 4) / 255])
                        .set_style(theme.text());
                }
            }
        }
    }
    buf.set_stringn(
        area.x,
        area.y + area.height - 1,
        caption,
        area.width as usize,
        theme.dim(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::tree::tui::theme::{PaletteName, Tier};
    #[test]
    fn tiers_and_tiny_areas() {
        let img = PreviewRgba {
            width: 1,
            height: 1,
            orig_width: 1,
            orig_height: 1,
            format: "PNG",
            pixels: vec![255, 0, 0, 255],
        };
        for tier in [Tier::T0, Tier::T1, Tier::T2, Tier::T3] {
            let theme = Theme::new(PaletteName::RosePine, tier);
            let area = Rect::new(0, 0, 4, 3);
            let mut buf = Buffer::empty(area);
            draw(area, &img, &theme, &mut buf);
            let symbols: String = buf.content.iter().map(|c| c.symbol()).collect();
            if tier >= Tier::T2 {
                let cell = buf.content.iter().find(|c| c.symbol() == "▀").unwrap();
                if tier == Tier::T3 {
                    assert_eq!(cell.fg, Color::Rgb(255, 0, 0));
                    assert_eq!(cell.bg, Color::Rgb(255, 0, 0));
                } else {
                    assert_eq!(cell.fg, Color::Indexed(196));
                }
            } else {
                assert!(!symbols.contains('▀'));
            }
            for size in [Rect::new(0, 0, 0, 0), Rect::new(0, 0, 1, 1)] {
                let mut b = Buffer::empty(size);
                draw(size, &img, &theme, &mut b);
            }
        }
    }
}

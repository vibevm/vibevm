#![deny(unsafe_code)]
use super::{Theme, Tier};
use crate::commands::tree::tui::theme::{
    Rgb, Role,
    tier::{indexed_rgb, quantize_256},
};
use ratatui_core::{buffer::Buffer, layout::Rect, style::Color};
pub(crate) fn mute(buf: &mut Buffer, row: Rect, t: &Theme) {
    let selected = t.selection().bg;
    let base = t.role_rgb(Role::Base);
    let mix = |a: u8, b: u8| ((65 * u16::from(a) + 35 * u16::from(b) + 50) / 100) as u8;
    let mut cached = None;
    for p in row.positions() {
        let c = &mut buf[p];
        if c.symbol() == " " || Some(c.bg) == selected {
            continue;
        }
        if let Some((from, to)) = cached
            && from == c.fg
        {
            c.fg = to;
            continue;
        }
        let fg = match t.tier() {
            Tier::T0 => return,
            Tier::T1 => t.context_muted().fg.unwrap_or(c.fg),
            tier => {
                let Rgb(r, g, b) = match c.fg {
                    Color::Rgb(r, g, b) => Rgb(r, g, b),
                    Color::Indexed(i) => indexed_rgb(i),
                    _ => continue,
                };
                let rgb = Rgb(mix(r, base.0), mix(g, base.1), mix(b, base.2));
                if tier == Tier::T2 {
                    quantize_256(rgb)
                } else {
                    Color::Rgb(rgb.0, rgb.1, rgb.2)
                }
            }
        };
        cached = Some((c.fg, fg));
        c.fg = fg;
    }
}

//! Stateless widgets. Render with `Widget` or collect routing geometry with `render_with_hits`.
use crate::{Glyphs, UiTier, UiTokens};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
    widgets::Widget,
};
use unicode_width::UnicodeWidthStr;

pub mod modal;
pub mod ribbon;
pub mod search_settings;
pub mod slim_bar;
pub mod terminal_pane;
pub mod window_frame;

pub use modal::*;
pub use ribbon::*;
pub use search_settings::*;
pub use slim_bar::*;
pub use terminal_pane::*;
pub use window_frame::*;

#[cfg(test)]
mod tests;

fn width(text: &str) -> u16 {
    text.width().try_into().unwrap_or(u16::MAX)
}

fn centered(a: Rect, w: u16, h: u16) -> Rect {
    Rect::new(
        a.x + a.width.saturating_sub(w) / 2,
        a.y + a.height.saturating_sub(h) / 2,
        w.min(a.width),
        h.min(a.height),
    )
}

fn row(a: Rect, i: u16) -> Rect {
    if i >= a.height {
        return Rect::default();
    }
    Rect::new(a.x, a.y + i, a.width, 1)
}

fn take(a: &mut Rect, n: u16) -> Rect {
    let w = n.min(a.width);
    let part = Rect::new(a.x, a.y, w, a.height);
    a.x += w;
    a.width -= w;
    part
}

fn fill(buf: &mut Buffer, a: Rect, s: Style) {
    for y in a.y..a.bottom() {
        for x in a.x..a.right() {
            let c = &mut buf[(x, y)];
            c.reset();
            c.set_style(s);
        }
    }
}

fn label(buf: &mut Buffer, a: Rect, text: &str, s: Style) {
    if !a.is_empty() {
        buf.set_stringn(a.x, a.y, text, a.width as usize, s);
    }
}

fn selection(tier: UiTier) -> Style {
    match tier {
        UiTier::T0 => Style::default().add_modifier(Modifier::REVERSED),
        UiTier::T3 => UiTokens::rose_pine().selection,
    }
}

fn border(buf: &mut Buffer, a: Rect, tier: UiTier, s: Style) -> Rect {
    if a.width < 2 || a.height < 2 {
        return Rect::default();
    }
    let g = Glyphs::for_tier(tier);
    let [tl, tr, bl, br] = g.corners;
    let mut put = |x: u16, y: u16, ch: char| {
        let c = &mut buf[(x, y)];
        c.reset();
        c.set_char(ch).set_style(s);
    };
    for (y, l, r) in [(a.y, tl, tr), (a.bottom() - 1, bl, br)] {
        put(a.x, y, l);
        put(a.right() - 1, y, r);
        for x in a.x + 1..a.right() - 1 {
            put(x, y, g.horizontal);
        }
    }
    for y in a.y + 1..a.bottom() - 1 {
        put(a.x, y, g.vertical);
        put(a.right() - 1, y, g.vertical);
    }
    Rect::new(a.x + 1, a.y + 1, a.width - 2, a.height - 2)
}

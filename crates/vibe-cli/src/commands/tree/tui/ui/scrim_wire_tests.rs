use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier},
};

use super::scrim::ScrimCache;
use crate::commands::tree::tui::theme::{PaletteName, Role, Theme, Tier};

#[test]
fn scrim_skips_invisible_blank_fg_and_preserves_reset_bg_while_shading_visible_cells() {
    let area = Rect::new(0, 0, 6, 2);
    let exclude = Rect::new(5, 1, 1, 1);
    let t3 = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let mut cache = ScrimCache::new();

    let mut buf = Buffer::empty(area);
    // (0, 0): plain space on default terminal Reset background -> unchanged (0 dirty cells).
    buf[(0, 0)].set_symbol(" ").set_fg(Color::Rgb(217, 119, 87));
    // (1, 0): visible glyph on default terminal Reset background -> fg scrimmed, bg stays Reset.
    buf[(1, 0)].set_symbol("A").set_fg(Color::Rgb(217, 119, 87));
    // (2, 0): plain space on colored selection bar -> bg scrimmed, invisible fg unchanged.
    buf[(2, 0)]
        .set_symbol(" ")
        .set_fg(Color::Rgb(217, 119, 87))
        .set_bg(t3.color(Role::Accent));
    // (3, 0): reversed space on default background -> fg is visible as block bg, so fg scrimmed.
    buf[(3, 0)]
        .set_symbol(" ")
        .set_fg(Color::Rgb(217, 119, 87))
        .set_style(ratatui_core::style::Style::new().add_modifier(Modifier::REVERSED));
    // (4, 0): plain space with DIM on Reset background -> DIM stripped, colors unchanged.
    buf[(4, 0)]
        .set_symbol(" ")
        .set_style(ratatui_core::style::Style::new().add_modifier(Modifier::DIM));

    assert!(!cache.apply(area, exclude, &mut buf, &t3));

    assert_eq!(buf[(0, 0)].fg, Color::Rgb(217, 119, 87));
    assert_eq!(buf[(0, 0)].bg, Color::Reset);

    assert_ne!(buf[(1, 0)].fg, Color::Rgb(217, 119, 87));
    assert_eq!(buf[(1, 0)].bg, Color::Reset);

    assert_eq!(buf[(2, 0)].fg, Color::Rgb(217, 119, 87));
    assert_ne!(buf[(2, 0)].bg, t3.color(Role::Accent));
    assert_ne!(buf[(2, 0)].bg, Color::Reset);

    assert_ne!(buf[(3, 0)].fg, Color::Rgb(217, 119, 87));
    assert_eq!(buf[(3, 0)].bg, Color::Reset);

    assert!(!buf[(4, 0)].modifier.contains(Modifier::DIM));
    assert_eq!(buf[(4, 0)].bg, Color::Reset);

    // Fingerprint must distinguish a plain space from a visible glyph at the same (fg, bg).
    let mut buf_blank = Buffer::empty(Rect::new(0, 0, 2, 1));
    buf_blank[(0, 0)]
        .set_symbol(" ")
        .set_fg(Color::Rgb(217, 119, 87));
    let mut buf_glyph = Buffer::empty(Rect::new(0, 0, 2, 1));
    buf_glyph[(0, 0)]
        .set_symbol("X")
        .set_fg(Color::Rgb(217, 119, 87));
    assert!(!cache.apply(Rect::new(0, 0, 2, 1), Rect::default(), &mut buf_blank, &t3));
    assert!(!cache.apply(Rect::new(0, 0, 2, 1), Rect::default(), &mut buf_glyph, &t3));
    assert_eq!(buf_blank[(0, 0)].fg, Color::Rgb(217, 119, 87));
    assert_ne!(buf_glyph[(0, 0)].fg, Color::Rgb(217, 119, 87));
}

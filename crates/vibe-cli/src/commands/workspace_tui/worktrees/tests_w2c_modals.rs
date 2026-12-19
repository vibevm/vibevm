#![deny(unsafe_code)]
use ratatui_core::{buffer::Buffer, layout::Rect, style::Color};

use crate::commands::tree::tui::theme::{PaletteName, Theme, Tier};

fn seed_backdrop(area: Rect) -> Buffer {
    let mut buf = Buffer::empty(area);
    for pos in area.positions() {
        buf[pos]
            .set_symbol("b")
            .set_fg(Color::Rgb(210, 90, 60))
            .set_bg(Color::Rgb(35, 55, 115));
    }
    buf
}

#[test]
fn merge_modal_uses_unified_window_scrim_modal_surface_and_t0_double_border() {
    let area = Rect::new(0, 0, 100, 20);
    let rows = vec![
        "From: feature".into(),
        "Into: main".into(),
        "[ Merge ]   [ Cancel ]".into(),
    ];

    let t3 = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let mut buf = seed_backdrop(area);
    super::draw_rows(rows.clone(), area, &mut buf, &t3);
    assert_ne!(buf[(2, 0)].fg, Color::Rgb(210, 90, 60));
    assert_ne!(buf[(2, 0)].bg, Color::Rgb(35, 55, 115));

    assert_eq!(buf[(50, 10)].bg, Color::Rgb(43, 42, 38));

    let t0_utf8 = Theme::new(PaletteName::MisanthropicDark, Tier::T0).with_unicode_frames(true);
    let mut buf = seed_backdrop(area);
    super::draw_rows(rows.clone(), area, &mut buf, &t0_utf8);
    let corner = area
        .positions()
        .find(|&pos| buf[pos].symbol() == "+")
        .expect("T0 uses ASCII even on UTF-8 terminals");
    assert!(corner.x > 0 && corner.y > 0);
    assert_eq!(buf[(area.width - corner.x - 2, corner.y)].symbol(), "=");
    assert_eq!(buf[(2, 0)].fg, Color::Rgb(210, 90, 60));
    let t0_ascii = Theme::new(PaletteName::MisanthropicDark, Tier::T0);
    let mut ascii = seed_backdrop(area);
    super::draw_rows(rows, area, &mut ascii, &t0_ascii);
    assert_eq!(ascii[corner].symbol(), "+");
    assert!(ascii.content.iter().all(|c| c.symbol().is_ascii()));
}

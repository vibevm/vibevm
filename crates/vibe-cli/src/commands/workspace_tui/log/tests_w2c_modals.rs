#![deny(unsafe_code)]
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier},
};

use super::{
    super::{
        LogScreenState,
        history_ops::{HistoryDangerModal, Rewrite},
    },
    Overlay,
};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::theme::{PaletteName, Theme, Tier},
};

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
fn history_danger_shrinks_to_content_scrims_backdrop_and_uses_modal_surface() {
    let area = Rect::new(0, 0, 120, 36);
    let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let state = LogScreenState::default();
    let overlay = Overlay::HistoryDanger(HistoryDangerModal::new(
        Rewrite::Reset("1".repeat(40)),
        None,
        None,
    ));
    let mut buf = seed_backdrop(area);
    overlay.draw(area, &mut buf, &theme, UiLang::En, &state);

    // Must NOT be fullscreen at 120x36: top-left corner stays backdrop, scrimmed without DIM.
    assert_eq!(buf[(1, 1)].symbol(), "b");
    assert_ne!(buf[(1, 1)].fg, Color::Rgb(210, 90, 60));
    assert_ne!(buf[(1, 1)].bg, Color::Rgb(35, 55, 115));
    for pos in area.positions() {
        assert!(!buf[pos].modifier.contains(Modifier::DIM));
    }

    // Popup shrunk narrower than 120 and uses the raised modal surface token (#2b2a26).
    let right_border = (0..area.width)
        .rev()
        .find(|&x| buf[(x, 18)].symbol() == "│")
        .expect("right popup border on center row");
    assert!(right_border < area.width - 1);
    assert_eq!(buf[(right_border - 1, 18)].bg, Color::Rgb(43, 42, 38));

    // DeleteTag popup also routes through unified Window (scrim + T0 ASCII even with UTF-8 frame preference).
    let delete = Overlay::DeleteTag("v1.0".into(), "abcdef1".into(), false);
    let t0_utf8 = Theme::new(PaletteName::MisanthropicDark, Tier::T0).with_unicode_frames(true);
    let mut buf = seed_backdrop(area);
    delete.draw(area, &mut buf, &t0_utf8, UiLang::En, &state);
    assert!(area.positions().any(|p| buf[p].symbol() == "+"));
    assert_eq!(buf[(1, 1)].fg, Color::Rgb(210, 90, 60));

    let t0_ascii = Theme::new(PaletteName::MisanthropicDark, Tier::T0);
    let mut buf = seed_backdrop(area);
    delete.draw(area, &mut buf, &t0_ascii, UiLang::En, &state);
    assert!(area.positions().any(|p| buf[p].symbol() == "="));
}

#[test]
fn log_menu_popup_fits_rows_without_trailing_empty_lines() {
    let area = Rect::new(0, 0, 120, 36);
    let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let state = LogScreenState::default();
    let menu = Overlay::Menu(0);
    let mut buf = seed_backdrop(area);
    menu.draw(area, &mut buf, &theme, UiLang::En, &state);

    let bottom_border_y = (0..area.height)
        .rev()
        .find(|&y| (0..area.width).any(|x| buf[(x, y)].symbol() == "╰"))
        .expect("bottom border of Menu popup");
    let left_x = (0..area.width)
        .find(|&x| buf[(x, bottom_border_y)].symbol() == "╰")
        .expect("left border of Menu popup");
    let right_x = (0..area.width)
        .rev()
        .find(|&x| buf[(x, bottom_border_y)].symbol() == "╯")
        .expect("right border of Menu popup");

    // Last interior row directly above the bottom border must contain non-space menu text.
    let last_row_has_text =
        ((left_x + 1)..right_x).any(|x| buf[(x, bottom_border_y - 1)].symbol() != " ");
    assert!(
        last_row_has_text,
        "Menu popup should fit its rows tightly without wasted trailing empty rows"
    );
}

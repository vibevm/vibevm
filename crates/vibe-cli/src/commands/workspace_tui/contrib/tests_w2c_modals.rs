#![deny(unsafe_code)]
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier},
};

use super::{Modal, draw_with_hits};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::{PaletteName, Theme, Tier},
        ui::hit_map::{HitMap, HitTarget},
    },
    workspace_tui::contrib::ContribState,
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
fn contrib_name_modal_shrinks_to_content_scrims_backdrop_and_uses_modal_surface() {
    let area = Rect::new(0, 0, 120, 36);
    let state = ContribState::default();
    let modal = Modal::Name {
        rename: false,
        value: "core".into(),
        focus: 0,
    };

    let t3 = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let mut buf = seed_backdrop(area);
    let mut hits = HitMap::default();
    draw_with_hits(&modal, &state, area, &mut buf, &t3, UiLang::En, &mut hits);

    assert_eq!(hits.hit(0, 0), Some(HitTarget::Block));
    assert_eq!(buf[(2, 2)].symbol(), "b");
    assert_ne!(buf[(2, 2)].fg, Color::Rgb(210, 90, 60));
    assert_ne!(buf[(2, 2)].bg, Color::Rgb(35, 55, 115));
    for pos in area.positions() {
        assert!(!buf[pos].modifier.contains(Modifier::DIM));
    }
    // Compact popup (< 75% height): row 5 is still backdrop while center is raised modal surface.
    assert_eq!(buf[(60, 5)].symbol(), "b");
    assert_eq!(buf[(60, 18)].bg, Color::Rgb(43, 42, 38));

    let t0_utf8 = Theme::new(PaletteName::MisanthropicDark, Tier::T0).with_unicode_frames(true);
    let mut buf = seed_backdrop(area);
    let mut hits = HitMap::default();
    draw_with_hits(
        &modal,
        &state,
        area,
        &mut buf,
        &t0_utf8,
        UiLang::En,
        &mut hits,
    );
    // System dialogs enforce ASCII even with an explicit Unicode frame preference.
    assert!(area.positions().all(|p| buf[p].symbol().is_ascii()));
    assert!(area.positions().any(|p| buf[p].symbol() == "+"));
    assert_eq!(buf[(2, 2)].fg, Color::Rgb(210, 90, 60));

    let t0_ascii = Theme::new(PaletteName::MisanthropicDark, Tier::T0);
    let mut buf = seed_backdrop(area);
    let mut hits = HitMap::default();
    draw_with_hits(
        &modal,
        &state,
        area,
        &mut buf,
        &t0_ascii,
        UiLang::En,
        &mut hits,
    );
    assert!(area.positions().any(|p| buf[p].symbol() == "="));
}

#[test]
fn empty_name_does_not_offer_submit_but_cancel_is_clickable() {
    let area = Rect::new(0, 0, 85, 22);
    let mut hits = HitMap::default();
    let mut buf = Buffer::empty(area);
    let modal = Modal::Name {
        rename: false,
        value: String::new(),
        focus: 1,
    };
    draw_with_hits(
        &modal,
        &ContribState::default(),
        area,
        &mut buf,
        &Theme::new(PaletteName::MisanthropicDark, Tier::T0),
        UiLang::Ru,
        &mut hits,
    );
    let text = buf.content().iter().map(|c| c.symbol()).collect::<String>();
    assert!(text.contains("Введите название"));
    assert!(!text.contains("Enter:"));
    assert!(area.positions().any(|p| matches!(
        hits.hit(p.x, p.y),
        Some(HitTarget::ContribModal {
            focus: 2,
            activate: true,
            ..
        })
    )));
    assert!(!area.positions().any(|p| matches!(
        hits.hit(p.x, p.y),
        Some(HitTarget::ContribModal {
            focus: 1,
            activate: true,
            ..
        })
    )));
}

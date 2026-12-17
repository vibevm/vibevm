use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier},
    text::Line,
};

use super::{
    danger_modal::{DangerModal, DangerModalState},
    hit_map::{HitMap, HitTarget},
    modal_frame::{MODAL_BUTTON_GAP, ModalAir, ModalCheckbox, popup_size, render_checkbox},
    window::Window,
};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::theme::{PaletteName, Theme, Tier},
};

fn seed_colorful_backdrop(area: Rect) -> Buffer {
    let mut buf = Buffer::empty(area);
    for pos in area.positions() {
        buf[pos]
            .set_symbol("a")
            .set_fg(Color::Rgb(220, 80, 60))
            .set_bg(Color::Rgb(40, 60, 110));
    }
    buf
}

fn row_text(buf: &Buffer, area: Rect, y: u16) -> String {
    (area.x..area.right())
        .map(|x| buf[(x, y)].symbol())
        .collect()
}

#[test]
fn window_scrims_backdrop_across_tiers_without_dim_and_uses_modal_surface() {
    let area = Rect::new(0, 0, 40, 14);
    let popup = Window::popup_rect(area, 20, 6);
    assert_eq!(popup, Rect::new(10, 4, 20, 6));

    let t3 = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let mut buf = seed_colorful_backdrop(area);
    let inner = Window::centered(area, &mut buf, "Confirm", 20, 6, &t3);
    assert_eq!(inner, Rect::new(11, 5, 18, 4));
    assert_eq!(buf[(11, 5)].bg, Color::Rgb(43, 42, 38));
    assert_ne!(buf[(2, 2)].fg, Color::Rgb(220, 80, 60));
    assert_ne!(buf[(2, 2)].bg, Color::Rgb(40, 60, 110));
    assert!(row_text(&buf, area, 4).contains(" Confirm "));
    for pos in area.positions() {
        assert!(!buf[pos].modifier.contains(Modifier::DIM));
    }

    let t2 = Theme::new(PaletteName::MisanthropicDark, Tier::T2);
    let mut buf = seed_colorful_backdrop(area);
    let _ = Window::centered(area, &mut buf, "Confirm", 20, 6, &t2);
    assert!(matches!(buf[(2, 2)].fg, Color::Indexed(232..=255)));
    assert!(matches!(buf[(2, 2)].bg, Color::Indexed(232..=255)));
    for pos in area.positions() {
        assert!(!buf[pos].modifier.contains(Modifier::DIM));
    }

    let t1_dark = Theme::new(PaletteName::MisanthropicDark, Tier::T1);
    let mut buf = seed_colorful_backdrop(area);
    let _ = Window::centered(area, &mut buf, "Confirm", 20, 6, &t1_dark);
    assert_eq!(buf[(2, 2)].fg, Color::DarkGray);
    assert_eq!(buf[(2, 2)].bg, Color::Black);
    for pos in area.positions() {
        assert!(!buf[pos].modifier.contains(Modifier::DIM));
    }

    let t1_light = Theme::new(PaletteName::MisanthropicLight, Tier::T1);
    let mut buf = seed_colorful_backdrop(area);
    let _ = Window::centered(area, &mut buf, "Confirm", 20, 6, &t1_light);
    assert_eq!(buf[(2, 2)].fg, Color::Gray);
    assert_eq!(buf[(2, 2)].bg, Color::White);

    let t0_utf8 = Theme::new(PaletteName::MisanthropicDark, Tier::T0).with_unicode_frames(true);
    let mut buf = seed_colorful_backdrop(area);
    let _ = Window::centered(area, &mut buf, "Confirm", 20, 6, &t0_utf8);
    assert_eq!(buf[(2, 2)].fg, Color::Rgb(220, 80, 60));
    assert_eq!(buf[(2, 2)].bg, Color::Rgb(40, 60, 110));
    assert_eq!(buf[(10, 4)].symbol(), "╔");
    assert_eq!(buf[(29, 4)].symbol(), "╗");
    assert_eq!(buf[(10, 9)].symbol(), "╚");
    assert_eq!(buf[(29, 9)].symbol(), "╝");
    assert_eq!(buf[(10, 5)].symbol(), "║");
    assert_eq!(buf[(28, 4)].symbol(), "═");
    assert!(buf[(12, 4)].modifier.contains(Modifier::REVERSED));

    let t0_ascii = Theme::new(PaletteName::MisanthropicDark, Tier::T0);
    let mut buf = seed_colorful_backdrop(area);
    let _ = Window::centered(area, &mut buf, "Confirm", 20, 6, &t0_ascii);
    assert_eq!(buf[(2, 2)].fg, Color::Rgb(220, 80, 60));
    assert_eq!(buf[(10, 4)].symbol(), "+");
    assert_eq!(buf[(29, 4)].symbol(), "+");
    assert_eq!(buf[(10, 5)].symbol(), "|");
    assert_eq!(buf[(28, 4)].symbol(), "=");
    assert!(buf[(12, 4)].modifier.contains(Modifier::REVERSED));
}

#[test]
fn nested_modals_dim_first_modal_while_keeping_top_modal_bright() {
    let area = Rect::new(0, 0, 60, 20);
    let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let mut buf = seed_colorful_backdrop(area);
    let _ = Window::centered(area, &mut buf, Line::raw("Outer"), 44, 14, &theme);
    assert_eq!(buf[(10, 5)].bg, Color::Rgb(43, 42, 38));

    let _ = Window::centered_with(
        area,
        &mut buf,
        Line::styled(" Inner ", theme.danger_badge()),
        22,
        6,
        theme.danger_border(),
        &theme,
    );
    assert_ne!(buf[(10, 5)].bg, Color::Rgb(43, 42, 38));
    assert_eq!(buf[(21, 8)].bg, Color::Rgb(43, 42, 38));
    for pos in area.positions() {
        assert!(!buf[pos].modifier.contains(Modifier::DIM));
    }
}

#[test]
fn danger_modal_uses_unified_window_centered_buttons_and_collapses_on_small_screen() {
    let area = Rect::new(0, 0, 80, 24);
    let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let mut buf = seed_colorful_backdrop(area);
    let mut hits = HitMap::default();
    let state = DangerModalState::new();
    let modal = DangerModal::new(
        "Delete branch feature-x?",
        vec!["3 unmerged commits will be detached".into()],
        "This action cannot be undone",
        UiLang::En,
    );
    modal.render_with_hits(area, &mut buf, &theme, &state, &mut hits);

    assert_ne!(buf[(1, 1)].fg, Color::Rgb(220, 80, 60));
    for pos in area.positions() {
        assert!(!buf[pos].modifier.contains(Modifier::DIM));
    }

    let span = |approve: bool| -> (u16, u16, u16) {
        let mut xs: Vec<(u16, u16)> = area
            .positions()
            .filter(|&p| matches!(hits.hit(p.x, p.y), Some(HitTarget::Danger { approve: a, .. }) if a == approve))
            .map(|p| (p.x, p.y))
            .collect();
        xs.sort_by_key(|&(x, y)| (y, x));
        assert!(!xs.is_empty());
        let y = xs[0].1;
        assert!(xs.iter().all(|&(_, row)| row == y));
        (xs[0].0, xs[xs.len() - 1].0 + 1, y)
    };
    let (cancel_l, cancel_r, btn_y) = span(false);
    let (confirm_l, confirm_r, confirm_y) = span(true);
    assert_eq!(btn_y, confirm_y);
    assert!(confirm_l >= cancel_r + MODAL_BUTTON_GAP);

    let popup_left = (0..area.width)
        .find(|&x| buf[(x, btn_y)].symbol() == "│")
        .expect("left border");
    let popup_right = (0..area.width)
        .rev()
        .find(|&x| buf[(x, btn_y)].symbol() == "│")
        .expect("right border");
    let left_gap = cancel_l - (popup_left + 1);
    let right_gap = popup_right - confirm_r;
    assert!(left_gap.abs_diff(right_gap) <= 1);
    assert_eq!(buf[(popup_left + 1, btn_y)].bg, Color::Rgb(43, 42, 38));
    let above_blank = ((popup_left + 1)..popup_right).all(|x| buf[(x, btn_y - 1)].symbol() == " ");
    assert!(above_blank, "expected blank row above centered buttons");

    let small = Rect::new(0, 0, 40, 12);
    let mut small_buf = seed_colorful_backdrop(small);
    let mut small_hits = HitMap::default();
    modal.render_with_hits(small, &mut small_buf, &theme, &state, &mut small_hits);
    assert!(small.positions().any(|p| matches!(
        small_hits.hit(p.x, p.y),
        Some(HitTarget::Danger { approve: false, .. })
    )));
    assert!(small.positions().any(|p| matches!(
        small_hits.hit(p.x, p.y),
        Some(HitTarget::Danger { approve: true, .. })
    )));
}

#[test]
fn modal_air_collapses_vertical_before_horizontal_and_checkbox_indents_sublabel() {
    let full = ModalAir::for_inner(Rect::new(0, 0, 40, 12), 6, 2, 30);
    assert_eq!(
        full,
        ModalAir {
            pad_x: 2,
            pad_y: 1,
            block_gap: 1
        }
    );

    let drop_gap = ModalAir::for_inner(Rect::new(0, 0, 40, 8), 6, 2, 30);
    assert_eq!(
        drop_gap,
        ModalAir {
            pad_x: 2,
            pad_y: 1,
            block_gap: 0
        }
    );

    let drop_pad_y = ModalAir::for_inner(Rect::new(0, 0, 40, 6), 6, 2, 30);
    assert_eq!(
        drop_pad_y,
        ModalAir {
            pad_x: 2,
            pad_y: 0,
            block_gap: 0
        }
    );

    let drop_pad_x_1 = ModalAir::for_inner(Rect::new(0, 0, 32, 6), 6, 2, 30);
    assert_eq!(
        drop_pad_x_1,
        ModalAir {
            pad_x: 1,
            pad_y: 0,
            block_gap: 0
        }
    );

    let drop_pad_x_0 = ModalAir::for_inner(Rect::new(0, 0, 30, 6), 6, 2, 30);
    assert_eq!(
        drop_pad_x_0,
        ModalAir {
            pad_x: 0,
            pad_y: 0,
            block_gap: 0
        }
    );

    let (w, h) = popup_size(Rect::new(0, 0, 50, 20), 20, 4, 1, 24, 60, 8, 18);
    assert_eq!((w, h), (26, 9));

    let area = Rect::new(0, 0, 36, 4);
    let mut buf = Buffer::empty(area);
    let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let rows = render_checkbox(
        area,
        0,
        &mut buf,
        &ModalCheckbox {
            label: "Force push with lease",
            sublabel: Some("Rejects if remote moved"),
            checked: true,
            focused: false,
        },
        &theme,
    );
    assert_eq!(rows, 2);
    assert!(row_text(&buf, area, 0).starts_with("[x] Force push with lease"));
    assert!(row_text(&buf, area, 1).starts_with("    Rejects if remote moved"));
}

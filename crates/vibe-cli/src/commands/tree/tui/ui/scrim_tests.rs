use super::scrim::{ScrimCache, apply_scrim_cached};
use crate::commands::tree::tui::theme::{PaletteName, Role, Theme, Tier};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
};

fn seed_colorful_buffer(area: Rect, theme: &Theme) -> Buffer {
    let mut buf = Buffer::empty(area);
    for y in area.y..area.bottom() {
        for x in area.x..area.right() {
            let fg = if (x + y) % 2 == 0 {
                theme.color(Role::Accent)
            } else {
                theme.color(Role::Foam)
            };
            let bg = theme.color(Role::Surface0);
            buf[(x, y)]
                .set_symbol("A")
                .set_style(Style::new().fg(fg).bg(bg));
        }
    }
    buf
}

#[test]
fn w2_modal_surface_token_is_raised_2b2a26_on_misanthropic_dark_and_tier_safe() {
    let dark_t3 = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    assert_eq!(dark_t3.modal_surface().bg, Some(Color::Rgb(43, 42, 38)));
    assert_ne!(dark_t3.modal_surface().bg, dark_t3.surface().bg);
    assert!(!dark_t3.modal_surface().add_modifier.contains(Modifier::DIM));

    let dark_t2 = Theme::new(PaletteName::MisanthropicDark, Tier::T2);
    assert!(matches!(
        dark_t2.modal_surface().bg,
        Some(Color::Indexed(_))
    ));

    let dark_t0 = Theme::new(PaletteName::MisanthropicDark, Tier::T0);
    assert_eq!(dark_t0.modal_surface().bg, Some(Color::Reset));
    assert!(!dark_t0.uses_unicode_frames());
    let dark_t0_utf8 = dark_t0.with_unicode_frames(true);
    assert!(dark_t0_utf8.uses_unicode_frames());
    assert_eq!(dark_t0_utf8.tier(), Tier::T0);
}

#[test]
fn w2_scrim_variant_b_desaturates_shifts_55pct_never_uses_dim_across_t3_t2_t1_t0() {
    let area = Rect::new(0, 0, 20, 10);
    let modal = Rect::new(5, 3, 10, 4);

    // T3: desaturated gray shifted 55% toward #141413, zero Modifier::DIM, modal rect untouched.
    let t3 = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let mut buf = seed_colorful_buffer(area, &t3);
    buf[(0, 0)].set_style(
        Style::new()
            .fg(Color::Rgb(217, 119, 87))
            .bg(Color::Rgb(34, 33, 30))
            .add_modifier(Modifier::DIM),
    );
    let mut cache = ScrimCache::new();
    assert!(!cache.apply(area, modal, &mut buf, &t3));
    let cell = &buf[(0, 0)];
    assert!(!cell.modifier.contains(Modifier::DIM));
    let Color::Rgb(r, g, b) = cell.fg else {
        panic!("T3 scrimmed fg must be Rgb, got {:?}", cell.fg);
    };
    // Accent #d97757 -> luma ~138 -> 45%*138 + 55%*20 ~= 73 (near-neutral gray).
    assert!(
        r.abs_diff(g) <= 2 && g.abs_diff(b) <= 2,
        "must be gray: ({r},{g},{b})"
    );
    assert!((65..=82).contains(&r), "expected ~73 shifted fg, got {r}");
    // Inside excluded modal rect: untouched.
    assert_eq!(buf[(6, 4)].bg, t3.color(Role::Surface0));

    // T2: strictly xterm grayscale ramp 232..=255, no DIM.
    let t2 = Theme::new(PaletteName::MisanthropicDark, Tier::T2);
    let mut buf2 = seed_colorful_buffer(area, &t2);
    cache.apply(area, modal, &mut buf2, &t2);
    assert!(
        matches!(buf2[(0, 0)].fg, Color::Indexed(232..=255)),
        "T2 fg must use grayscale ramp 232..=255, got {:?}",
        buf2[(0, 0)].fg
    );
    assert!(
        matches!(buf2[(0, 0)].bg, Color::Indexed(232..=255)),
        "T2 bg must use grayscale ramp 232..=255, got {:?}",
        buf2[(0, 0)].bg
    );
    assert!(!buf2[(0, 0)].modifier.contains(Modifier::DIM));

    // T1: uniform dark gray on dark palette.
    let t1 = Theme::new(PaletteName::MisanthropicDark, Tier::T1);
    let mut buf1 = seed_colorful_buffer(area, &t1);
    cache.apply(area, modal, &mut buf1, &t1);
    assert_eq!(buf1[(0, 0)].fg, Color::DarkGray);
    assert_eq!(buf1[(0, 0)].bg, Color::Black);
    assert!(!buf1[(0, 0)].modifier.contains(Modifier::DIM));

    // T0: background completely unchanged.
    let t0 = Theme::new(PaletteName::MisanthropicDark, Tier::T0);
    let mut buf0 = seed_colorful_buffer(area, &t0);
    let before_fg = buf0[(0, 0)].fg;
    let before_bg = buf0[(0, 0)].bg;
    cache.apply(area, modal, &mut buf0, &t0);
    assert_eq!(buf0[(0, 0)].fg, before_fg);
    assert_eq!(buf0[(0, 0)].bg, before_bg);
}

#[test]
fn w2_scrim_cache_hits_on_unchanged_backdrop_and_dims_nested_modals() {
    let area = Rect::new(0, 0, 30, 12);
    let modal1 = Rect::new(4, 2, 22, 8);
    let modal2 = Rect::new(8, 4, 14, 4);
    let t3 = Theme::new(PaletteName::MisanthropicDark, Tier::T3);

    // Repeated draws over identical backdrop hit cache on second call.
    let mut buf_a = seed_colorful_buffer(area, &t3);
    let mut buf_b = buf_a.clone();
    let mut cache = ScrimCache::new();
    assert!(!cache.apply(area, modal1, &mut buf_a, &t3));
    assert!(cache.apply(area, modal1, &mut buf_b, &t3));
    assert_eq!(buf_a[(0, 0)].fg, buf_b[(0, 0)].fg);
    assert_eq!(buf_a[(0, 0)].bg, buf_b[(0, 0)].bg);

    // Nested modal: draw modal1 raised surface + bright text, then apply modal2 scrim.
    for y in modal1.y..modal1.bottom() {
        for x in modal1.x..modal1.right() {
            buf_a[(x, y)].set_style(
                Style::new()
                    .fg(t3.color(Role::Accent))
                    .bg(Color::Rgb(43, 42, 38)),
            );
        }
    }
    let modal1_edge_before = buf_a[(5, 3)].fg;
    assert!(!cache.apply(area, modal2, &mut buf_a, &t3));
    assert_ne!(
        buf_a[(5, 3)].fg,
        modal1_edge_before,
        "lower modal outside nested modal2 must be dimmed into backdrop"
    );
    assert_eq!(
        buf_a[(10, 5)].bg,
        Color::Rgb(43, 42, 38),
        "inner modal2 rect must remain excluded from scrim"
    );

    // Smoke-check thread-local entry point.
    let mut buf_tl = seed_colorful_buffer(area, &t3);
    let _ = apply_scrim_cached(area, modal1, &mut buf_tl, &t3);
    let mut buf_tl2 = seed_colorful_buffer(area, &t3);
    assert!(apply_scrim_cached(area, modal1, &mut buf_tl2, &t3));
}

use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier},
};

use super::scrim::ScrimCache;
use crate::commands::tree::tui::theme::{PaletteName, Role, Theme, Tier};

#[test]
fn scrim_skips_clean_blanks_preserves_reset_bg_and_coalesces_dirty_blank_fg() {
    let area = Rect::new(0, 0, 6, 2);
    let exclude = Rect::new(5, 1, 1, 1);
    let t3 = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let mut cache = ScrimCache::new();

    let mut buf = Buffer::empty(area);
    // (0, 0): plain space on default terminal Reset background -> unchanged (0 dirty cells).
    buf[(0, 0)].set_symbol(" ").set_fg(Color::Rgb(217, 119, 87));
    // (1, 0): visible glyph on default terminal Reset background -> fg scrimmed, bg stays Reset.
    buf[(1, 0)].set_symbol("A").set_fg(Color::Rgb(217, 119, 87));
    // (2, 0): plain space on colored selection bar (bg changes) -> bg scrimmed, fg coalesces to active pen.
    buf[(2, 0)]
        .set_symbol(" ")
        .set_fg(Color::Rgb(217, 119, 87))
        .set_bg(t3.color(Role::Accent));
    // (3, 0): reversed space on default background -> fg is visible as block bg, so fg scrimmed.
    buf[(3, 0)]
        .set_symbol(" ")
        .set_fg(Color::Rgb(217, 119, 87))
        .set_style(ratatui_core::style::Style::new().add_modifier(Modifier::REVERSED));
    // (4, 0): plain space with DIM on Reset background -> DIM stripped, fg coalesced to pen, bg stays Reset.
    buf[(4, 0)]
        .set_symbol(" ")
        .set_style(ratatui_core::style::Style::new().add_modifier(Modifier::DIM));

    assert!(!cache.apply(area, exclude, &mut buf, &t3));

    assert_eq!(buf[(0, 0)].fg, Color::Rgb(217, 119, 87));
    assert_eq!(buf[(0, 0)].bg, Color::Reset);

    assert_ne!(buf[(1, 0)].fg, Color::Rgb(217, 119, 87));
    assert_eq!(buf[(1, 0)].bg, Color::Reset);

    // Dirty blank space coalesces fg to the preceding visible cell's scrimmed pen (zero SGR toggle).
    assert_eq!(buf[(2, 0)].fg, buf[(1, 0)].fg);
    assert_ne!(buf[(2, 0)].bg, t3.color(Role::Accent));
    assert_ne!(buf[(2, 0)].bg, Color::Reset);

    assert_ne!(buf[(3, 0)].fg, Color::Rgb(217, 119, 87));
    assert_eq!(buf[(3, 0)].bg, Color::Reset);

    assert!(!buf[(4, 0)].modifier.contains(Modifier::DIM));
    assert_eq!(buf[(4, 0)].fg, buf[(3, 0)].fg);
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

#[test]
fn scrim_t3_merges_near_identical_mid_grays_and_keeps_base_exact() {
    let area = Rect::new(0, 0, 4, 1);
    let t3 = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let base = t3.color(Role::Base);
    let mut buf = Buffer::empty(area);
    buf[(0, 0)]
        .set_symbol("│")
        .set_fg(t3.color(Role::Border))
        .set_bg(base);
    buf[(1, 0)]
        .set_symbol("●")
        .set_fg(t3.color(Role::Accent))
        .set_bg(base);
    buf[(2, 0)]
        .set_symbol("m")
        .set_fg(t3.color(Role::Muted))
        .set_bg(base);
    buf[(3, 0)]
        .set_symbol(" ")
        .set_fg(t3.color(Role::Text))
        .set_bg(base);

    let mut cache = ScrimCache::new();
    assert!(!cache.apply(area, Rect::default(), &mut buf, &t3));

    // Near-identical mid-grays (Border, Accent, Muted) collapse to one T3 gray step.
    assert_eq!(buf[(0, 0)].fg, buf[(1, 0)].fg);
    assert_eq!(buf[(1, 0)].fg, buf[(2, 0)].fg);
    assert!(matches!(buf[(0, 0)].fg, Color::Rgb(_, _, _)));

    // Explicit Role::Base background stays exact so Base-painted blank cells stay clean (0 dirty).
    assert_eq!(buf[(0, 0)].bg, base);
    assert_eq!(buf[(3, 0)].bg, base);
    assert_eq!(buf[(3, 0)].fg, t3.color(Role::Text));
}

#[test]
fn scrim_bridges_short_inter_word_space_gaps_but_leaves_long_runs_clean() {
    let area = Rect::new(0, 0, 16, 1);
    let t3 = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let base = t3.color(Role::Base);
    let text = t3.color(Role::Text);
    let mut buf = Buffer::empty(area);
    for x in 0..16 {
        buf[(x, 0)].set_symbol(" ").set_fg(text).set_bg(base);
    }
    // "A  B" (2-space gap: bridged to avoid 8-9 B cursor-move escape), then 10 spaces, then "C".
    buf[(0, 0)].set_symbol("A");
    buf[(3, 0)].set_symbol("B");
    buf[(14, 0)].set_symbol("C");

    let mut cache = ScrimCache::new();
    assert!(!cache.apply(area, Rect::default(), &mut buf, &t3));

    // Short 2-space gap between A and B inherits A's scrimmed fg (emitted as 2 B spaces, no MoveTo).
    assert_eq!(buf[(1, 0)].fg, buf[(0, 0)].fg);
    assert_eq!(buf[(2, 0)].fg, buf[(0, 0)].fg);
    assert_eq!(buf[(1, 0)].bg, base);

    // Long 10-space gap between B and C stays clean (original fg) so ratatui jumps with 1 MoveTo.
    for x in 4..14 {
        assert_eq!(buf[(x, 0)].fg, text);
        assert_eq!(buf[(x, 0)].bg, base);
    }
}

#[test]
fn scrim_t3_fg_uses_uniform_neutral_band_and_preserves_inverse_base_pill_text() {
    let area = Rect::new(0, 0, 6, 1);
    let dark = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let base = dark.color(Role::Base);
    let mut buf = Buffer::empty(area);
    for (x, (sym, role)) in [
        ("●", Role::Gold),
        ("b", Role::Foam),
        ("d", Role::Muted),
        ("h", Role::Subtext),
        ("T", Role::Text),
    ]
    .into_iter()
    .enumerate()
    {
        buf[(x as u16, 0)]
            .set_symbol(sym)
            .set_fg(dark.color(role))
            .set_bg(base);
    }
    // Inverse active-tab pill: Base text on Accent background keeps readable dark Base fg.
    buf[(5, 0)]
        .set_symbol("4")
        .set_fg(base)
        .set_bg(dark.color(Role::Accent));

    let mut cache = ScrimCache::new();
    assert!(!cache.apply(area, Rect::default(), &mut buf, &dark));
    for x in 1..5 {
        assert_eq!(
            buf[(x, 0)].fg,
            buf[(0, 0)].fg,
            "all backdrop text roles share one T3 neutral scrimmed fg band"
        );
    }
    assert_eq!(
        buf[(5, 0)].fg,
        base,
        "inverse Base foreground on shaded pill remains exact Base for contrast"
    );
    assert_ne!(buf[(5, 0)].bg, base);

    // Light warm palette uses its own uniform neutral gray band with zero channel drift.
    let light = Theme::new(PaletteName::MisanthropicLight, Tier::T3);
    let lbase = light.color(Role::Base);
    let mut lbuf = Buffer::empty(Rect::new(0, 0, 2, 1));
    lbuf[(0, 0)]
        .set_symbol("F")
        .set_fg(light.color(Role::Foam))
        .set_bg(lbase);
    lbuf[(1, 0)]
        .set_symbol("T")
        .set_fg(light.color(Role::Text))
        .set_bg(lbase);
    assert!(!cache.apply(Rect::new(0, 0, 2, 1), Rect::default(), &mut lbuf, &light));
    assert_eq!(lbuf[(0, 0)].fg, lbuf[(1, 0)].fg);
    let Color::Rgb(r, g, b) = lbuf[(0, 0)].fg else {
        panic!("expected T3 Rgb foreground");
    };
    assert_eq!((r, g), (g, b), "scrimmed light fg must stay neutral gray");
}

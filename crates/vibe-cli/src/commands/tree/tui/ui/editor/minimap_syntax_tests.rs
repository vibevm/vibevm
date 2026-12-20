#![deny(unsafe_code)]
use std::sync::Arc;

use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier},
};
use ropey::Rope;

use super::{
    MarginMarker, MinimapCapabilities, MinimapConfig, MinimapProvider, MinimapStyle,
    MinimapTokenColors, MinimapWidth, OverviewRulerMargin, RightMarginMode, RightMarginProvider,
    build_search_marker_bins,
};
use crate::commands::tree::tui::theme::{PaletteName, Role, SyntaxToken, Theme, Tier};

#[test]
fn minimap_tints_nonblank_cells_from_cached_tokens_and_recolors_on_theme_swap() {
    let text = "pub fn alpha() {}\nlet s = \"hello\";\n// comment line\n".repeat(4);
    let rope = Rope::from_str(&text);
    let mut line_tokens = Vec::new();
    for line in 0..rope.len_lines() {
        let tok = match line % 3 {
            0 => Some(SyntaxToken::Keyword),
            1 => Some(SyntaxToken::String),
            _ => Some(SyntaxToken::Comment),
        };
        line_tokens.push(tok);
    }
    let snapshot = Arc::new(MinimapTokenColors::from_line_tokens(line_tokens));
    let config = MinimapConfig {
        style: MinimapStyle::Braille,
        width: MinimapWidth::Normal,
        visible: true,
        capabilities: MinimapCapabilities {
            area_width: 120,
            supports_braille: true,
            tier: Tier::T3,
        },
    };
    let provider = MinimapProvider::new(rope, config).with_syntax_tokens(Arc::clone(&snapshot));
    let area = Rect::new(0, 0, 10, 12);

    let dark = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let mut buf_dark = Buffer::empty(area);
    provider.render_column(area, 12, 0, 4, &[], &dark, &mut buf_dark);

    let expected_fg: Vec<Color> = [
        dark.syntax_style(SyntaxToken::Keyword).fg.unwrap(),
        dark.syntax_style(SyntaxToken::String).fg.unwrap(),
        dark.syntax_style(SyntaxToken::Comment).fg.unwrap(),
    ]
    .into_iter()
    .collect();
    let mut tinted = 0usize;
    let mut thumb_tinted = 0usize;
    for y in 0..area.height {
        for x in 0..area.width {
            let cell = &buf_dark[(x, y)];
            if cell.symbol() != " " {
                assert!(
                    expected_fg.contains(&cell.fg),
                    "nonblank minimap cell at ({x},{y}) must use syntax fg, got {:?}",
                    cell.fg
                );
                tinted += 1;
                if cell.bg == dark.color(Role::Surface1) {
                    thumb_tinted += 1;
                }
            }
        }
    }
    assert!(tinted > 0);
    assert!(
        thumb_tinted > 0,
        "viewport thumb background must survive syntax tint"
    );

    // Swapping theme recolors immediately with the exact same immutable snapshot.
    let light = Theme::new(PaletteName::MisanthropicLight, Tier::T3);
    let mut buf_light = Buffer::empty(area);
    provider.render_column(area, 12, 0, 4, &[], &light, &mut buf_light);
    assert_ne!(buf_dark[(0, 0)].fg, buf_light[(0, 0)].fg);
}

#[test]
fn search_marker_bins_bound_to_height_prioritize_active_hit_and_preserve_thumb() {
    // 10,000 lines, 500 hits -> bounded to <= height (20) markers, active hit wins its bin.
    let hits: Vec<usize> = (0..500).map(|i| i * 20).collect();
    let active = Some(40);
    let bins = build_search_marker_bins(&hits, active, 10_000, 20);
    assert!(!bins.is_empty());
    assert!(bins.len() <= 20);
    assert!(
        bins.iter()
            .any(|m| m.line == 40 && m.role == Role::Selection),
        "active hit must win its bin with Role::Selection: {bins:?}"
    );
    assert!(
        bins.iter().any(|m| m.role != Role::Accent),
        "non-active hits must carry a distinct non-Accent role"
    );

    // OverviewRulerMargin preserves thumb glyph when marker collides with thumb, plus T0 modifier.
    let ruler = OverviewRulerMargin {
        mode: RightMarginMode::Overview,
    };
    let area = Rect::new(0, 0, 1, 10);
    let markers = vec![
        MarginMarker {
            kind: crate::commands::tree::tui::ui::editor::right_margin::MarkKind::Match,
            line: 2,
            role: Role::Accent,
        },
        MarginMarker {
            kind: crate::commands::tree::tui::ui::editor::right_margin::MarkKind::Match,
            line: 90,
            role: Role::Gold,
        },
    ];
    let t3 = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let mut buf3 = Buffer::empty(area);
    ruler.render_column(area, 100, 0, 30, &markers, &t3, &mut buf3);
    assert_eq!(
        buf3[(0, 0)].symbol(),
        "█",
        "thumb glyph must survive marker collision"
    );
    assert_eq!(buf3[(0, 0)].fg, t3.color(Role::Accent));
    assert_eq!(buf3[(0, 9)].symbol(), "*", "off-thumb search match");
    assert_eq!(buf3[(0, 9)].fg, t3.color(Role::Gold));

    let t0 = Theme::new(PaletteName::MisanthropicDark, Tier::T0);
    let mut buf0 = Buffer::empty(area);
    ruler.render_column(area, 100, 0, 30, &markers, &t0, &mut buf0);
    assert_eq!(buf0[(0, 0)].symbol(), "#");
    assert!(
        buf0[(0, 0)]
            .modifier
            .intersects(Modifier::REVERSED | Modifier::UNDERLINED),
        "T0 marker on thumb must remain distinguishable via modifier"
    );
    assert_eq!(buf0[(0, 9)].symbol(), "*");
}

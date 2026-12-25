//! Client-local drag feedback over the last composed scene.
use crate::{
    compositor::{CompositorLayer, LayerSurface},
    input::Direction,
};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier},
    text::Line,
    widgets::Widget,
};
use vibe_mux::wm::{self, floating::SnapZone};
use vibe_tui_kit::{
    UiLang, UiTier, UiTokens,
    theme::palette::{ACC, ACCD, BG, TXT},
    widgets::{WindowFrame, WindowHits},
};

/// The host supplies the single overlay placement from the tiled projection.
pub fn floating_frame(
    cells: &mut Buffer,
    tier: UiTier,
    lang: UiLang,
    title: &str,
    active: bool,
) -> WindowHits {
    WindowFrame {
        tier,
        title,
        active,
        lock_badge: Some(lang.tr(" floating ", " плавает ")),
    }
    .render_with_hits(cells.area, cells)
}

/// Pass the resulting cell as a Border region to the input router.
pub fn drag_handle(border: Rect, tier: UiTier) -> LayerSurface {
    let rect = Rect::new(
        border.x + border.width / 2,
        border.y + border.height / 2,
        border.width.min(1),
        border.height.min(1),
    );
    let mut cells = Buffer::empty(rect);
    let glyph = if border.height > border.width {
        "↔"
    } else {
        "↕"
    };
    Line::styled(
        glyph,
        UiTokens::for_tier(tier)
            .key_tip
            .add_modifier(Modifier::BOLD),
    )
    .render(rect, &mut cells);
    LayerSurface {
        id: 0x916,
        layer: CompositorLayer::Overlay,
        rect,
        exclusive_zone: Default::default(),
        cells,
        opacity_dim: false,
    }
}

fn blend(from: Color, to: Color, percent: u16) -> Color {
    let (Color::Rgb(r, g, b), Color::Rgb(x, y, z)) = (from, to) else {
        return from;
    };
    let mix =
        |a: u8, b: u8| ((u16::from(a) * (100 - percent) + u16::from(b) * percent + 50) / 100) as u8;
    Color::Rgb(mix(r, x), mix(g, y), mix(b, z))
}

/// `windows` covers visible windows only. Copy the underlay because compositor
/// surfaces are opaque; never punch dashed glyphs through a pane or its frame.
pub fn snap_preview(
    scene: &Buffer,
    area: wm::Rect,
    windows: &[Rect],
    edge: Direction,
    tier: UiTier,
    lang: UiLang,
) -> LayerSurface {
    let (zone, title) = match edge {
        Direction::Right => (SnapZone::Right, lang.tr("Right half", "Правая половина")),
        Direction::Left => (SnapZone::Left, lang.tr("Left half", "Левая половина")),
        Direction::Up => (SnapZone::Top, lang.tr("Top half", "Верхняя половина")),
        Direction::Down => (SnapZone::Bottom, lang.tr("Bottom half", "Нижняя половина")),
    };
    let r = zone.preview(area);
    let rect = Rect::new(r.x, r.y, r.width, r.height).intersection(scene.area);
    let mut cells = Buffer::empty(rect);
    let t = UiTokens::for_tier(tier);
    for y in rect.y..rect.bottom() {
        for x in rect.x..rect.right() {
            let cell = &mut cells[(x, y)];
            cell.clone_from(&scene[(x, y)]);
            let horizontal = y == rect.y || y + 1 == rect.bottom();
            let boundary = horizontal || x == rect.x || x + 1 == rect.right();
            let point = Rect::new(x, y, 1, 1);
            let covered = windows.iter().any(|w| w.intersects(point));
            if tier == UiTier::T3 {
                let bg = if cell.bg == Color::Reset { BG } else { cell.bg };
                let fg = if cell.fg == Color::Reset {
                    TXT
                } else {
                    cell.fg
                };
                cell.bg = blend(bg, ACCD, 28);
                cell.fg = blend(fg, cell.bg, 50);
                if boundary && covered {
                    cell.bg = blend(cell.bg, ACC, 45);
                }
            } else if boundary && covered {
                cell.modifier.insert(Modifier::REVERSED);
            }
            if boundary && !covered {
                Line::styled(if horizontal { "┄" } else { "┆" }, t.dock_active)
                    .render(point, &mut cells);
            }
        }
    }
    let label = Line::styled(format!(" {title} "), t.key_tip.add_modifier(Modifier::BOLD));
    let w = rect.width.min(label.width() as u16);
    let x = rect.x + (rect.width - w) / 2;
    let slots = (rect.y..rect.bottom()).map(|y| Rect::new(x, y, w, 1));
    if let Some(slot) = slots
        .filter(|s| windows.iter().all(|win| !win.intersects(*s)))
        .min_by_key(|s| s.y.abs_diff(rect.y + rect.height / 2))
    {
        label.render(slot, &mut cells);
    }
    LayerSurface {
        id: 0x915,
        layer: CompositorLayer::Overlay,
        rect,
        exclusive_zone: Default::default(),
        cells,
        opacity_dim: false,
    }
}

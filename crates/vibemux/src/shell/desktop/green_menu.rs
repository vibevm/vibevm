//! Green-button popover (Ctrl+B >). Indices follow visual navigation order.
use super::slim_bar::label;
use crate::{
    compositor::{CompositorLayer, LayerSurface},
    shell::host::Display,
};
use ratatui_core::{buffer::Buffer, layout::Rect, style::Modifier};
use vibe_tui_kit::{UiTier, UiTokens, widgets::ModalFrame};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Left,
    Right,
    Top,
    Bottom,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    Full,
    Zoom,
    OwnDesktop,
    GridSlot,
    ToggleFloating,
    FixedSize,
    Minimize,
    Close,
}
use Action::*;
const TILES: [(Action, &str); 9] = [
    (Left, "▌"),
    (Right, "▐"),
    (Top, "▀"),
    (Bottom, "▄"),
    (TopLeft, "▘"),
    (TopRight, "▝"),
    (BottomLeft, "▖"),
    (BottomRight, "▗"),
    (Full, "█"),
];
const ITEMS: [(Action, &str, &str); 7] = [
    (Zoom, "Zoom", "Увеличить"),
    (OwnDesktop, "Move to own desktop", "На отдельный стол"),
    (GridSlot, "Move to grid slot", "Переместить в слот сетки"),
    (ToggleFloating, "Toggle floating", "Переключить плавание"),
    (FixedSize, "Fixed size", "Фиксированный размер"),
    (Minimize, "Minimize", "Свернуть"),
    (Close, "Close", "Закрыть"),
];
pub fn action(index: usize) -> Option<Action> {
    TILES
        .get(index)
        .map(|t| t.0)
        .or_else(|| ITEMS.get(index.checked_sub(TILES.len())?).map(|i| i.0))
}

pub fn render(d: Display, selected: usize) -> LayerSurface {
    let h = d.height.min(if d.height >= 15 { 13 } else { 10 });
    let w = d.width.min(40);
    let rect = Rect::new((d.width - w).min(6), (d.height - h).min(3), w, h);
    let mut cells = Buffer::empty(rect);
    let inner = ModalFrame {
        tier: d.tier,
        title: d.lang.tr(" Window · Ctrl+B > ", " Окно · Ctrl+B > "),
    }
    .render_inner(rect, &mut cells);
    let t = UiTokens::for_tier(d.tier);
    let style = |index| {
        if selected == index {
            if d.tier == UiTier::T0 {
                t.selection.add_modifier(Modifier::REVERSED)
            } else {
                t.selection.add_modifier(Modifier::BOLD)
            }
        } else {
            t.overlay
        }
    };
    let gap = u16::from(h >= 13);
    let tile = inner.width / 9;
    if !inner.is_empty() {
        for (i, (_, glyph)) in TILES.iter().enumerate() {
            let area = Rect::new(inner.x + i as u16 * tile, inner.y + gap, tile, 1);
            label(&mut cells, d.tier, area, &format!(" {glyph}"), style(i));
        }
        for (i, (_, en, ru)) in ITEMS.iter().enumerate() {
            let y = inner.y + 1 + gap * 2 + i as u16;
            if y >= inner.bottom() {
                break;
            }
            let text = format!("  {}", d.lang.tr(en, ru));
            label(
                &mut cells,
                d.tier,
                Rect::new(inner.x, y, inner.width, 1),
                &text,
                style(TILES.len() + i),
            );
        }
    }
    LayerSurface {
        id: 15,
        layer: CompositorLayer::Overlay,
        rect,
        cells,
        exclusive_zone: Default::default(),
        opacity_dim: false,
    }
}

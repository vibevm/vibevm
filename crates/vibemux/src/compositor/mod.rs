//! Stateless projection of immutable pane snapshots and client-owned surfaces.
mod ansi;
mod preview;
pub use ansi::encode_frame;
pub use preview::*;
use ratatui_core::{
    buffer::{Buffer, Cell},
    layout::Rect,
    style::{Color, Modifier, Style},
};
use vibe_mux::wm::{ExclusiveZones, WindowPlacement};
use vibe_tui_kit::theme::{UiTier, UiTokens};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompositorLayer {
    Background,
    Bottom,
    Top,
    Overlay,
}

#[derive(Debug, Clone)]
pub struct LayerSurface {
    pub id: u64,
    pub layer: CompositorLayer,
    pub rect: Rect,
    /// Layout reservation for the caller's work-area calculation.
    pub exclusive_zone: ExclusiveZones,
    pub cells: Buffer,
    /// Dim the scene behind this surface before painting it.
    pub opacity_dim: bool,
}

#[derive(Clone, Copy)]
pub struct WindowSurface<'a> {
    pub placement: WindowPlacement,
    pub cells: &'a SurfaceSnapshot,
    pub active: bool,
    pub size_owner: bool,
    pub fixed_size: bool,
}

pub struct Compositor {
    pub tier: UiTier,
}
impl Compositor {
    pub fn new(tier: UiTier) -> Self {
        Self { tier }
    }
    /// Stable ties follow submission order. All placements use screen coordinates.
    pub fn compose(
        &self,
        width: u16,
        height: u16,
        windows: &[WindowSurface<'_>],
        layers: &[LayerSurface],
    ) -> Buffer {
        let tokens = UiTokens::for_tier(self.tier);
        let mut frame = Buffer::filled(Rect::new(0, 0, width, height), blank(tokens.wallpaper));
        let mut visible: Vec<_> = windows.iter().filter(|w| !w.placement.minimized).collect();
        visible.sort_by_key(|w| w.placement.z_order);
        use CompositorLayer::*;
        for layer in [Background, Bottom, Top, Overlay] {
            for surface in layers.iter().filter(|s| s.layer == layer) {
                if surface.opacity_dim {
                    dim(&mut frame.content);
                }
                blit(
                    &mut frame,
                    surface.rect,
                    &surface.cells,
                    false,
                    false,
                    Style::default(),
                );
            }
            if layer == Background {
                for window in &visible {
                    let r = window.placement.rect;
                    let rect = Rect::new(r.x, r.y, r.width, r.height);
                    if self.tier == UiTier::T3 && window.placement.floating {
                        shadow(&mut frame, rect);
                    }
                    let style = if window.active {
                        tokens.window_active
                    } else {
                        tokens.window_inactive
                    };
                    blit(
                        &mut frame,
                        rect,
                        window.cells,
                        !window.size_owner || window.fixed_size,
                        !window.active,
                        style,
                    );
                }
            }
        }
        if self.tier == UiTier::T0 {
            for cell in &mut frame.content {
                cell.fg = Color::Reset;
                cell.bg = Color::Reset;
                cell.underline_color = Color::Reset;
            }
        }
        frame
    }
}
fn blank(style: Style) -> Cell {
    let mut c = Cell::default();
    c.set_style(style);
    c
}
fn dim(cells: &mut [Cell]) {
    for cell in cells {
        cell.modifier.insert(Modifier::DIM);
    }
}

/// Clip at the viewport, not at the source: dragging off screen never recenters a pane.
fn blit(frame: &mut Buffer, rect: Rect, src: &Buffer, center: bool, inactive: bool, style: Style) {
    let clip = rect.intersection(frame.area);
    if clip.is_empty() {
        return;
    }
    let dx = if center {
        rect.width.saturating_sub(src.area.width) / 2
    } else {
        0
    };
    let dy = if center {
        rect.height.saturating_sub(src.area.height) / 2
    } else {
        0
    };
    let stride = src.area.width as usize;
    let pad = blank(style);
    let width = clip.width as usize;
    for y in 0..clip.height {
        let i = (clip.y + y) as usize * frame.area.width as usize + clip.x as usize;
        let row = &mut frame.content[i..i + width];
        if y < dy || y - dy >= src.area.height || dx >= clip.width {
            row.fill(pad.clone());
        } else {
            let start = (y - dy) as usize * stride;
            let left = dx as usize;
            let n = stride.min(width - left);
            row[..left].fill(pad.clone());
            row[left..left + n].clone_from_slice(&src.content[start..start + n]);
            row[left + n..].fill(pad.clone());
        }
        if inactive {
            dim(row);
        }
    }
}

fn shadow(frame: &mut Buffer, r: Rect) {
    if r.is_empty() {
        return;
    }
    let stride = frame.area.width as usize;
    for distance in 1..=2 {
        let mut shade = |x: u16, y: u16| {
            if x >= frame.area.width || y >= frame.area.height {
                return;
            }
            let cell = &mut frame.content[y as usize * stride + x as usize];
            let darken = |color| {
                let scale = |v: u8| (v as u16 * (distance + 1) / (distance + 2)) as u8;
                match color {
                    Color::Rgb(r, g, b) => Color::Rgb(scale(r), scale(g), scale(b)),
                    other => other,
                }
            };
            cell.fg = darken(cell.fg);
            cell.bg = darken(cell.bg);
        };
        let right = r.right().saturating_add(distance - 1);
        let bottom = r.bottom().saturating_add(distance - 1);
        for y in r.y.saturating_add(distance)..bottom {
            shade(right, y);
        }
        for x in r.x.saturating_add(distance)..=right {
            shade(x, bottom);
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct AnimationState {
    duration_ms: u64,
}
impl AnimationState {
    pub fn new(tier: UiTier, reduced_motion: bool) -> Self {
        Self {
            duration_ms: if tier == UiTier::T3 && !reduced_motion {
                150
            } else {
                0
            },
        }
    }
    pub fn duration_ms(self) -> u64 {
        self.duration_ms
    }
    pub fn progress(self, elapsed_ms: u64) -> f32 {
        if elapsed_ms >= self.duration_ms {
            return 1.0;
        }
        let remaining = 1.0 - elapsed_ms as f32 / self.duration_ms as f32;
        1.0 - remaining * remaining * remaining
    }
}

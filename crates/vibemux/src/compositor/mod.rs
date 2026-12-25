#![deny(unsafe_code)]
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
use vibe_mux::{
    term::{Color as Ink, Grid},
    wm::{ExclusiveZones, WindowPlacement},
};
use vibe_tui_kit::theme::{UiTier, UiTokens, palette::*};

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
        self.compose_with_snap(width, height, windows, layers, None)
    }

    /// Preview above windows below the supplied z order, behind the dragged window.
    pub fn compose_with_snap(
        &self,
        width: u16,
        height: u16,
        windows: &[WindowSurface<'_>],
        layers: &[LayerSurface],
        snap: Option<(Rect, i32)>,
    ) -> Buffer {
        let tokens = UiTokens::for_tier(self.tier);
        let mut frame = Buffer::filled(Rect::new(0, 0, width, height), blank(tokens.wallpaper));
        if self.tier == UiTier::T3 {
            let dot = mix(BG, ACCD, 45);
            for y in 0..height {
                let start = (11 - (2 * (y % 11)) % 11) % 11;
                for x in (start..width).step_by(11) {
                    frame[(x, y)].set_symbol("·").set_fg(dot);
                }
            }
        }
        let mut visible: Vec<_> = windows.iter().filter(|w| !w.placement.minimized).collect();
        visible.sort_by_key(|w| w.placement.z_order);
        use CompositorLayer::*;
        for layer in [Background, Bottom, Top, Overlay] {
            for surface in layers.iter().filter(|s| s.layer == layer) {
                if surface.opacity_dim {
                    scrim(&mut frame.content, self.tier);
                }
                blit(
                    &mut frame,
                    surface.rect,
                    &surface.cells,
                    false,
                    None,
                    Style::default(),
                );
            }
            if layer == Background {
                let split = snap.map_or(visible.len(), |(_, z)| {
                    visible.partition_point(|w| w.placement.z_order < z)
                });
                let draw = |frame: &mut Buffer, group: &[&WindowSurface<'_>]| {
                    if group.is_empty() {
                        return;
                    }
                    let mut shadows = if self.tier == UiTier::T3 {
                        vec![0u8; frame.content.len()]
                    } else {
                        Vec::new()
                    };
                    for window in group {
                        let r = window.placement.rect;
                        let rect = Rect::new(r.x, r.y, r.width, r.height);
                        if !shadows.is_empty() {
                            shadow(&mut shadows, frame.area, rect, window.placement.floating);
                        }
                        let style = if window.active {
                            tokens.window_active
                        } else {
                            tokens.window_inactive
                        };
                        blit(
                            frame,
                            rect,
                            window.cells,
                            !window.size_owner || window.fixed_size,
                            (!window.active).then_some(self.tier),
                            style,
                        );
                    }
                    for (cell, strength) in frame.content.iter_mut().zip(shadows) {
                        if strength != 0 {
                            cell.fg = mix(cell.fg, Color::Black, strength);
                            cell.bg = mix_bg(cell.bg, Color::Black, strength);
                        }
                    }
                };
                draw(&mut frame, &visible[..split]);
                if let Some((zone, _)) = snap {
                    tint_snap(&mut frame, zone, &visible[..split], self.tier);
                    draw(&mut frame, &visible[split..]);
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
fn tint_snap(frame: &mut Buffer, zone: Rect, windows: &[&WindowSurface<'_>], tier: UiTier) {
    let clip = zone.intersection(frame.area);
    for y in clip.y..clip.bottom() {
        for x in clip.x..clip.right() {
            let cell = &mut frame[(x, y)];
            if tier == UiTier::T3 {
                cell.bg = mix_bg(cell.bg, ACCD, 28);
                cell.fg = mix(cell.fg, cell.bg, 50);
            }
            let vertical = x == zone.x || x + 1 == zone.right();
            if !vertical && y != zone.y && y + 1 != zone.bottom() {
                continue;
            }
            if windows.iter().any(|w| {
                let r = w.placement.rect;
                Rect::new(r.x, r.y, r.width, r.height).contains((x, y).into())
            }) {
                if tier == UiTier::T3 {
                    cell.bg = mix_bg(cell.bg, ACC, 45);
                }
            } else {
                cell.set_symbol(if vertical { "┆" } else { "┄" })
                    .set_fg(ACC);
            }
        }
    }
}

fn blank(style: Style) -> Cell {
    let mut c = Cell::default();
    c.set_style(style);
    c
}
fn mix(from: Color, to: Color, percent: u8) -> Color {
    let [r, g, b] = ansi::rgb(from, TXT);
    let [tr, tg, tb] = ansi::rgb(to, BG);
    let p = u16::from(percent);
    let blend = |a: u8, b: u8| ((u16::from(a) * (100 - p) + u16::from(b) * p + 50) / 100) as u8;
    Color::Rgb(blend(r, tr), blend(g, tg), blend(b, tb))
}
fn mix_bg(from: Color, to: Color, percent: u8) -> Color {
    mix(if from == Color::Reset { BG } else { from }, to, percent)
}
fn scrim(cells: &mut [Cell], tier: UiTier) {
    for cell in cells {
        if tier == UiTier::T0 {
            cell.modifier.insert(Modifier::DIM);
        } else {
            // Dark panels keep their depth. On bright terminal fills, dim both
            // channels toward the canvas so dark ink never picks up the fill.
            if ansi::rgb(cell.bg, BG).into_iter().any(|c| c >= 128) {
                cell.fg = mix(cell.fg, BG, 75);
                cell.bg = mix_bg(cell.bg, BG, 75);
            } else {
                if cell.fg != BG {
                    cell.fg = mix(cell.fg, cell.bg, 65);
                }
                cell.bg = mix_bg(cell.bg, BG, 35);
            }
        }
    }
}

/// Clip at the viewport, not at the source: dragging off screen never recenters a pane.
fn blit(
    frame: &mut Buffer,
    rect: Rect,
    src: &Buffer,
    center: bool,
    inactive: Option<UiTier>,
    style: Style,
) {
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
        if let Some(tier) = inactive {
            for cell in row {
                if tier == UiTier::T0 {
                    cell.modifier.insert(Modifier::DIM);
                } else if cell.fg != FAINT
                    && !(y == 0 && cell.symbol() == "●" && matches!(cell.fg, RED | AMBER | GREEN))
                {
                    cell.fg = mix(cell.fg, cell.bg, 25);
                }
            }
        }
    }
}

// An opaque window replaces all shadow coverage beneath it. Resolve the
// remaining maximum once, before painting any foreground layers.
fn shadow(mask: &mut [u8], area: Rect, r: Rect, floating: bool) {
    let clip = r.intersection(area);
    if clip.is_empty() {
        return;
    }
    let stride = area.width as usize;
    for y in clip.y..clip.bottom() {
        let i = y as usize * stride + clip.x as usize;
        mask[i..i + clip.width as usize].fill(0);
    }
    if !floating {
        return;
    }
    let mut shade = |x: u16, y: u16| {
        let value = &mut mask[y as usize * stride + x as usize];
        *value = (*value).max(38);
    };
    if r.right() < area.width {
        for y in r.y + 1..clip.bottom() {
            shade(r.right(), y);
        }
    }
    if r.bottom() < area.height {
        for x in r.x + 1..=r.right().min(area.width - 1) {
            shade(x, r.bottom());
        }
    }
}

/// Decode a terminal surface grid into a window buffer inside `margin`.
pub fn blit_grid(grid: &Grid, margin: u16, active: bool, buf: &mut Buffer) {
    blit_grid_at(grid, margin, active, buf, 0);
}

pub fn blit_grid_at(
    grid: &Grid,
    margin: u16,
    active: bool,
    buf: &mut Buffer,
    scroll_offset: usize,
) {
    let grid = grid.viewport(scroll_offset);
    let inner_w = buf.area.width.saturating_sub(2 * margin) as usize;
    let inner_h = buf.area.height.saturating_sub(2 * margin) as usize;
    let start = (grid.y + 1).saturating_sub(inner_h);
    for (y, row) in grid.rows.iter().skip(start).take(inner_h).enumerate() {
        for (x, c) in row.cells.iter().take(inner_w).enumerate() {
            let cell = &mut buf[(x as u16 + margin, y as u16 + margin)];
            paint_cell(cell, c);
        }
    }
    if active && scroll_offset == 0 && grid.x < inner_w && grid.y.saturating_sub(start) < inner_h {
        buf[(grid.x as u16 + margin, (grid.y - start) as u16 + margin)]
            .modifier
            .insert(Modifier::REVERSED);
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

/// Copy the owner work area without scaling or changing pane geometry.
pub(crate) fn fit_canvas(
    c: &Compositor,
    work: Rect,
    src: &Buffer,
    zones: ExclusiveZones,
) -> Buffer {
    let mut dst = c.compose(work.width, work.height, &[], &[]);
    let width = src.area.width;
    let height = src.area.height.saturating_sub(zones.top + zones.bottom);
    let x = work.width.saturating_sub(width) / 2;
    let y = work.height.saturating_sub(height) / 2;
    let w = width.min(work.width);
    let h = height.min(work.height);
    if w == 0 || h == 0 {
        return dst;
    }
    for row in 0..h {
        let from = usize::from(row + zones.top) * usize::from(width);
        let to = usize::from(row + y) * usize::from(work.width) + usize::from(x);
        dst.content[to..to + w as usize].clone_from_slice(&src.content[from..from + w as usize]);
    }
    let style = UiTokens::for_tier(c.tier).slim_bar;
    if width > w {
        dst[(w - 1, y + h / 2)].set_symbol("▸").set_style(style);
    }
    if height > h {
        dst[(x + w / 2, h - 1)].set_symbol("▾").set_style(style);
    }
    dst
}

#[test]
fn remote_canvas_preserves_geometry_and_marks_clipped_axes() {
    let c = Compositor::new(UiTier::T0);
    let mut src = Buffer::empty(Rect::new(0, 0, 8, 6));
    src[(0, 1)].set_symbol("A");
    src[(7, 4)].set_symbol("B");
    let zones = ExclusiveZones {
        top: 1,
        bottom: 1,
        ..Default::default()
    };
    let large = fit_canvas(&c, Rect::new(0, 2, 12, 10), &src, zones);
    assert_eq!(large[(2, 3)].symbol(), "A");
    assert_eq!(large[(9, 6)].symbol(), "B");
    let small = fit_canvas(&c, Rect::new(0, 2, 6, 3), &src, zones);
    assert_eq!(small[(0, 0)].symbol(), "A");
    assert_eq!(small[(5, 1)].symbol(), "▸");
    assert_eq!(small[(3, 2)].symbol(), "▾");
}
fn paint_cell(cell: &mut Cell, c: &vibe_mux::term::Cell) {
    let ink = |c: Ink| match c {
        Ink::Default => Color::Reset,
        Ink::Indexed(i) => Color::Indexed(i),
        Ink::Rgb(r, g, b) => Color::Rgb(r, g, b),
    };
    let s = c.style;
    cell.set_symbol(&c.text).set_fg(ink(s.fg));
    if s.bg != Ink::Default {
        cell.set_bg(ink(s.bg));
    }
    for (yes, flag) in [
        (s.bold, Modifier::BOLD),
        (s.dim, Modifier::DIM),
        (s.italic, Modifier::ITALIC),
        (s.underline, Modifier::UNDERLINED),
        (s.reverse, Modifier::REVERSED),
        (s.strike, Modifier::CROSSED_OUT),
    ] {
        if yes {
            cell.modifier.insert(flag);
        }
    }
}

#[test]
fn opacity_dim_darkens_rgb_and_indexed_fills() {
    let rect = Rect::new(0, 0, 3, 1);
    let mut base = LayerSurface {
        id: 0,
        layer: CompositorLayer::Background,
        rect,
        exclusive_zone: Default::default(),
        cells: Buffer::empty(rect),
        opacity_dim: false,
    };
    for (x, bg) in [GREEN, Color::Indexed(46)].into_iter().enumerate() {
        base.cells[(x as u16, 0)].set_fg(TXT).set_bg(bg);
    }
    let overlay = LayerSurface {
        id: 1,
        layer: CompositorLayer::Overlay,
        rect: Rect::new(2, 0, 1, 1),
        cells: Buffer::empty(Rect::new(0, 0, 1, 1)),
        exclusive_zone: Default::default(),
        opacity_dim: true,
    };
    let frame = Compositor::new(UiTier::T3).compose(3, 1, &[], &[base, overlay]);
    for x in 0..2 {
        let cell = &frame[(x, 0)];
        assert!(ansi::rgb(cell.bg, BG)[1] < 100);
        assert_ne!(cell.fg, TXT);
    }
}

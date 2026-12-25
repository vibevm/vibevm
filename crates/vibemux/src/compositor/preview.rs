#![deny(unsafe_code)]
use ratatui_core::{
    buffer::{Buffer, Cell},
    layout::Rect,
};
use vibe_mux::term::Grid;

/// A frozen pane or widget buffer. Source coordinates are relative to its origin.
pub type SurfaceSnapshot = Buffer;

pub trait PreviewSource {
    fn dimensions(&self) -> (usize, usize);
    fn sample(&self, x: usize, y: usize) -> Cell;
}
impl PreviewSource for SurfaceSnapshot {
    fn dimensions(&self) -> (usize, usize) {
        (self.area.width.into(), self.area.height.into())
    }
    fn sample(&self, x: usize, y: usize) -> Cell {
        self.content[y * self.area.width as usize + x].clone()
    }
}
impl PreviewSource for Grid {
    fn dimensions(&self) -> (usize, usize) {
        (self.cols, self.rows.len())
    }
    fn sample(&self, x: usize, y: usize) -> Cell {
        let mut cell = Cell::default();
        // Grid rows omit trailing blank cells.
        if let Some(source) = self.rows[y].cells.get(x) {
            super::paint_cell(&mut cell, source);
        }
        cell
    }
}

/// Nearest-neighbor sampling touches only the miniature's cells, never the PTY.
pub fn thumbnail_surface(source: &impl PreviewSource, width: u16, height: u16) -> SurfaceSnapshot {
    let mut result = Buffer::empty(Rect::new(0, 0, width, height));
    let (w, h) = source.dimensions();
    if w == 0 || h == 0 {
        return result;
    }
    for y in 0..height as usize {
        for x in 0..width as usize {
            result.content[y * width as usize + x] =
                source.sample(x * w / width as usize, y * h / height as usize);
        }
    }
    result
}

#[test]
fn sgr_is_shared_between_grid_and_preview() {
    use ratatui_core::style::{Color, Modifier};
    use vibe_tui_kit::theme::palette::PANEL;
    let mut t = vibe_mux::term::Terminal::new(4, 2, 0);
    t.feed(b"\x1b[1;3;38;5;202;48;2;1;2;3mA\x1b[49mB");
    let mut b = Buffer::empty(Rect::new(0, 0, 4, 2));
    b[(1, 0)].bg = PANEL;
    super::blit_grid_at(t.grid(), 0, false, &mut b, 0);
    let a = t.grid().sample(0, 0);
    assert_eq!(a, b[(0, 0)]);
    assert_eq!(a.fg, Color::Indexed(202));
    assert_eq!(a.bg, Color::Rgb(1, 2, 3));
    assert!(a.modifier.contains(Modifier::BOLD | Modifier::ITALIC));
    assert_eq!(b[(1, 0)].bg, PANEL);
}

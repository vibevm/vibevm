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
            cell.set_symbol(&source.text);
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

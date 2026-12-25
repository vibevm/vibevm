//! Pure projections from stored desktop state to terminal cells.
pub mod floating;
pub mod grid;
pub mod intention;
pub mod memory;
pub mod projection;
pub mod split;
pub use intention::*;
pub use memory::ArrangementMemory;
pub use projection::*;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
}
impl Rect {
    pub const fn new(x: u16, y: u16, width: u16, height: u16) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Size {
    pub cols: u16,
    pub rows: u16,
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct ExclusiveZones {
    pub top: u16,
    pub bottom: u16,
    pub left: u16,
    pub right: u16,
}
pub fn work_area(outer: Rect, zones: ExclusiveZones) -> Rect {
    let inset = |origin: u16, len: u16, start: u16, end: u16| {
        let start = start.min(len);
        (
            origin.saturating_add(start),
            (len - start).saturating_sub(end),
        )
    };
    let (x, width) = inset(outer.x, outer.width, zones.left, zones.right);
    let (y, height) = inset(outer.y, outer.height, zones.top, zones.bottom);
    Rect::new(x, y, width, height)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesktopMode {
    Tiled,
    Grid,
    Floating,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowPlacement<Id = u64> {
    pub id: Id,
    pub rect: Rect,
    pub z_order: i32,
    pub floating: bool,
    pub minimized: bool,
}
pub trait WmPolicy<Id = u64> {
    fn mode(&self) -> DesktopMode;
    /// Back to front; None means the layout is invalid or cannot fit.
    fn arrange(&self, area: Rect) -> Option<Vec<WindowPlacement<Id>>>;
}

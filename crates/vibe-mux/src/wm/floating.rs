use super::{DesktopMode, Rect, WindowPlacement, WmPolicy};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    Start(i32),
    Center(i32),
    End(i32),
}
impl Anchor {
    fn nearest(pos: u16, origin: u16, len: u16, size: u16) -> Self {
        let start = i32::from(pos) - i32::from(origin);
        let free = i32::from(len) - i32::from(size);
        let end = free - start;
        let center = start - free / 2;
        if center.abs() < start.abs().min(end.abs()) {
            Self::Center(center)
        } else if start.abs() <= end.abs() {
            Self::Start(start)
        } else {
            Self::End(end)
        }
    }
    fn offset(self, free: i32) -> i32 {
        match self {
            Self::Start(n) => n,
            Self::Center(n) => (free / 2).saturating_add(n),
            Self::End(n) => free.saturating_sub(n),
        }
    }
    fn resolve(self, origin: u16, len: u16, size: u16) -> u16 {
        let free = i32::from(len.saturating_sub(size));
        origin.saturating_add(self.offset(free).clamp(0, free) as u16)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FloatingAnchor {
    pub horizontal: Anchor,
    pub vertical: Anchor,
    pub width: u16,
    pub height: u16,
}
impl FloatingAnchor {
    pub fn is_clamped(&self, area: Rect) -> bool {
        let clipped = |a: Anchor, len: u16, size: u16| {
            let free = i32::from(len) - i32::from(size);
            !(0..=free).contains(&a.offset(free))
        };
        clipped(self.horizontal, area.width, self.width)
            || clipped(self.vertical, area.height, self.height)
    }
    pub fn nearest(rect: Rect, area: Rect) -> Self {
        Self {
            horizontal: Anchor::nearest(rect.x, area.x, area.width, rect.width),
            vertical: Anchor::nearest(rect.y, area.y, area.height, rect.height),
            width: rect.width,
            height: rect.height,
        }
    }
    pub fn resolve(&self, area: Rect) -> Rect {
        Rect::new(
            self.horizontal.resolve(area.x, area.width, self.width),
            self.vertical.resolve(area.y, area.height, self.height),
            self.width.min(area.width),
            self.height.min(area.height),
        )
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnapZone {
    Left,
    Right,
    Top,
    Bottom,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    Full,
}
impl SnapZone {
    pub fn preview(self, area: Rect) -> Rect {
        use SnapZone::*;
        let mut r = area;
        let (w, h) = (area.width / 2, area.height / 2);
        match self {
            Left | TopLeft | BottomLeft => r.width = w,
            Right | TopRight | BottomRight => {
                r.x = r.x.saturating_add(w);
                r.width -= w;
            }
            _ => {}
        }
        match self {
            Top | TopLeft | TopRight => r.height = h,
            Bottom | BottomLeft | BottomRight => {
                r.y = r.y.saturating_add(h);
                r.height -= h;
            }
            _ => {}
        }
        r
    }
    /// Overlapping edge bands select the closer edge, preferring left/top ties.
    pub fn at(area: Rect, x: u16, y: u16, band: u16) -> Option<Self> {
        use SnapZone::*;
        let edge = |pos: u16, len: u16| {
            let end = len.checked_sub(pos)?.checked_sub(1)?;
            Some((pos.min(end) < band).then_some(pos <= end))
        };
        let x = edge(x.checked_sub(area.x)?, area.width)?;
        let y = edge(y.checked_sub(area.y)?, area.height)?;
        Some(match (x, y) {
            (Some(true), Some(true)) => TopLeft,
            (Some(false), Some(true)) => TopRight,
            (Some(true), Some(false)) => BottomLeft,
            (Some(false), Some(false)) => BottomRight,
            (Some(true), None) => Left,
            (Some(false), None) => Right,
            (None, Some(true)) => Top,
            (None, Some(false)) => Bottom,
            (None, None) => return None,
        })
    }
}
#[derive(Default)]
pub struct FloatingPolicy<Id = u64> {
    /// Stored back to front. Projection never writes clamped coordinates back.
    pub windows: Vec<(Id, FloatingAnchor)>,
}
impl FloatingPolicy {
    pub(crate) fn initial(area: Rect) -> FloatingAnchor {
        let half = SnapZone::TopLeft.preview(area);
        FloatingAnchor {
            horizontal: Anchor::Center(0),
            vertical: Anchor::Center(0),
            width: half.width.max(2),
            height: half.height.max(1),
        }
    }
    pub(crate) fn place(entry: super::FloatingEntry, area: Rect) -> Rect {
        Self::project(entry.anchor, area)
    }
}
impl<Id> FloatingPolicy<Id> {
    fn project(anchor: FloatingAnchor, area: Rect) -> Rect {
        anchor.resolve(area)
    }
}
impl<Id: Copy> WmPolicy<Id> for FloatingPolicy<Id> {
    fn mode(&self) -> DesktopMode {
        DesktopMode::Floating
    }
    fn arrange(&self, area: Rect) -> Option<Vec<WindowPlacement<Id>>> {
        self.windows
            .iter()
            .enumerate()
            .map(|(i, &(id, anchor))| {
                Some(WindowPlacement {
                    id,
                    rect: Self::project(anchor, area),
                    z_order: i.try_into().ok()?,
                    floating: true,
                    minimized: false,
                })
            })
            .collect()
    }
}

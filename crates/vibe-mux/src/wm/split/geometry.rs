use super::{Axis, Axis::*, PaneId, SplitNode};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WideRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}
#[derive(Debug)]
pub struct Geometry<Id = PaneId> {
    pub panes: Vec<(Id, WideRect)>,
    pub dividers: Vec<Divider>,
}
#[derive(Debug)]
pub struct Divider {
    pub bounds: WideRect,
    path: Vec<bool>,
    origin: u32,
    grab_offset: u32,
    span: u32,
    min: u32,
    max: u32,
    axis: Axis,
}
impl<Id> Default for Geometry<Id> {
    fn default() -> Self {
        Self {
            panes: vec![],
            dividers: vec![],
        }
    }
}
impl<Id> Geometry<Id> {
    pub fn hit(&self, x: u32, y: u32) -> Option<&Divider> {
        self.dividers.iter().find(|d| {
            let r = d.bounds;
            x >= r.x && y >= r.y && x - r.x < r.width && y - r.y < r.height
        })
    }
}
impl<Id: Copy + Eq> SplitNode<Id> {
    fn minimum(&self, a: Axis, m: u32, gap: u32) -> Option<u32> {
        match self {
            Self::Leaf(_) => Some(m.max(1)),
            Self::Split {
                axis,
                first,
                second,
                ..
            } => {
                let (x, y) = (first.minimum(a, m, gap)?, second.minimum(a, m, gap)?);
                if a == *axis {
                    x.checked_add(y)?.checked_add(gap)
                } else {
                    Some(x.max(y))
                }
            }
        }
    }
    /// Refuse undrawable layouts rather than emitting overlapping or zero-sized panes.
    pub fn geometry(&self, r: WideRect, min: (u32, u32)) -> Option<Geometry<Id>> {
        self.geometry_with_dividers(r, min, 1)
    }
    pub fn geometry_with_dividers(
        &self,
        r: WideRect,
        min: (u32, u32),
        divider_cells: u16,
    ) -> Option<Geometry<Id>> {
        let gap = u32::from(divider_cells);
        r.x.checked_add(r.width)?;
        r.y.checked_add(r.height)?;
        if r.width < self.minimum(Horizontal, min.0, gap)?
            || r.height < self.minimum(Vertical, min.1, gap)?
        {
            return None;
        }
        let mut out = Geometry::default();
        self.draw(r, min, gap, &mut vec![], &mut out)?;
        Some(out)
    }
    fn draw(
        &self,
        r: WideRect,
        m: (u32, u32),
        gap: u32,
        path: &mut Vec<bool>,
        out: &mut Geometry<Id>,
    ) -> Option<()> {
        match self {
            Self::Leaf(id) => out.panes.push((*id, r)),
            Self::Split {
                axis,
                ratio,
                first,
                second,
            } => {
                let (origin, span, size) = match axis {
                    Horizontal => (r.x, r.width - gap, m.0),
                    Vertical => (r.y, r.height - gap, m.1),
                };
                let min = first.minimum(*axis, size, gap)?;
                let max = span - second.minimum(*axis, size, gap)?;
                let cut = ((span as f32 * ratio).round() as u32).clamp(min, max);
                let rect = |start, len| match axis {
                    Horizontal => WideRect {
                        x: r.x + start,
                        width: len,
                        ..r
                    },
                    Vertical => WideRect {
                        y: r.y + start,
                        height: len,
                        ..r
                    },
                };
                out.dividers.push(Divider {
                    bounds: rect(cut.saturating_sub(u32::from(gap == 0)), gap.max(1)),
                    grab_offset: u32::from(gap == 0),
                    origin,
                    span,
                    min,
                    max,
                    path: path.clone(),
                    axis: *axis,
                });
                path.push(false);
                first.draw(rect(0, cut), m, gap, path, out)?;
                path.pop();
                path.push(true);
                second.draw(rect(cut + gap, span - cut), m, gap, path, out)?;
                path.pop();
            }
        }
        Some(())
    }
    pub fn drag(&mut self, d: &Divider, x: u32, y: u32) -> bool {
        let mut node = self;
        for right in &d.path {
            let Self::Split { first, second, .. } = node else {
                return false;
            };
            node = if *right { second } else { first }
        }
        let Self::Split { axis, ratio, .. } = node else {
            return false;
        };
        if *axis != d.axis {
            return false;
        }
        let pos = if *axis == Horizontal { x } else { y };
        *ratio = pos
            .saturating_add(d.grab_offset)
            .saturating_sub(d.origin)
            .clamp(d.min, d.max) as f32
            / d.span as f32;
        true
    }
}

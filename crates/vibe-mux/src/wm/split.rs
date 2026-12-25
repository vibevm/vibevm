//! Horizontal splits divide width; vertical splits divide height.
use super::{DesktopMode, Rect, Size, WindowPlacement, WmPolicy};
use serde::{Deserialize, Serialize};
mod geometry;
mod history;
pub use geometry::{Divider, Geometry, WideRect};
pub use history::Layout;
pub type PaneId = u64;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Axis {
    Horizontal,
    Vertical,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SplitNode<Id = PaneId> {
    Leaf(Id),
    Split {
        axis: Axis,
        ratio: f32,
        first: Box<Self>,
        second: Box<Self>,
    },
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum Preset {
    Focus,
    Pair(Axis),
    Main,
    Grid2,
    Grid3,
}
use Axis::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
pub enum DividerMode {
    Borderless = 0,
    Tiled = 1,
}
#[derive(Clone, Copy, Debug)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

pub struct TiledPolicy<Id = PaneId> {
    tree: SplitNode<Id>,
    zoom: Vec<Id>,
    pub divider_cells: u16,
    pub minimum: Size,
}
impl<Id: Copy + Eq> TiledPolicy<Id> {
    pub fn new(tree: SplitNode<Id>, mode: DividerMode) -> Self {
        Self {
            tree,
            zoom: vec![],
            divider_cells: mode as u16,
            minimum: Size { cols: 1, rows: 1 },
        }
    }
    pub fn tree(&self) -> &SplitNode<Id> {
        &self.tree
    }
    pub fn edit(&mut self, f: impl FnOnce(&mut SplitNode<Id>)) {
        f(&mut self.tree);
        self.zoom.retain(|id| self.tree.contains(*id));
    }
    pub fn toggle_zoom(&mut self, id: Id) -> bool {
        if !self.tree.contains(id) {
            return false;
        }
        if self.zoom.last() == Some(&id) {
            self.zoom.pop();
        } else {
            self.zoom.push(id);
        }
        true
    }
    pub fn pop_zoom(&mut self) -> Option<Id> {
        self.zoom.pop()
    }
    pub fn geometry(&self, area: Rect) -> Option<Geometry<Id>> {
        let zoom = self.zoom.last().copied().map(SplitNode::Leaf);
        zoom.as_ref().unwrap_or(&self.tree).geometry_with_dividers(
            WideRect {
                x: area.x.into(),
                y: area.y.into(),
                width: area.width.into(),
                height: area.height.into(),
            },
            (self.minimum.cols.into(), self.minimum.rows.into()),
            self.divider_cells,
        )
    }
    pub fn directional_focus(&self, area: Rect, id: Id, direction: Direction) -> Option<Id> {
        let panes = self.geometry(area)?.panes;
        let r = panes.iter().find(|p| p.0 == id)?.1;
        panes
            .into_iter()
            .filter(|(_, s)| match direction {
                Direction::Left => s.x + s.width <= r.x,
                Direction::Right => r.x + r.width <= s.x,
                Direction::Up => s.y + s.height <= r.y,
                Direction::Down => r.y + r.height <= s.y,
            })
            .min_by_key(|(_, s)| {
                let gap = |a: u32, b: u32, c: u32, d: u32| {
                    a.saturating_sub(c + d) + c.saturating_sub(a + b)
                };
                (
                    gap(r.x, r.width, s.x, s.width) + gap(r.y, r.height, s.y, s.height),
                    (2 * r.x + r.width).abs_diff(2 * s.x + s.width)
                        + (2 * r.y + r.height).abs_diff(2 * s.y + s.height),
                )
            })
            .map(|p| p.0)
    }
}
impl<Id: Copy + Eq> WmPolicy<Id> for TiledPolicy<Id> {
    fn mode(&self) -> DesktopMode {
        DesktopMode::Tiled
    }
    fn arrange(&self, area: Rect) -> Option<Vec<WindowPlacement<Id>>> {
        self.geometry(area)?
            .panes
            .into_iter()
            .map(|(id, r)| {
                Some(WindowPlacement {
                    id,
                    rect: Rect::new(
                        r.x.try_into().ok()?,
                        r.y.try_into().ok()?,
                        r.width as u16,
                        r.height as u16,
                    ),
                    z_order: 0,
                    floating: false,
                    minimized: false,
                })
            })
            .collect()
    }
}
impl<Id: Copy + Eq> SplitNode<Id> {
    /// Count contiguous same-axis stripes rather than unrelated nested leaves.
    pub fn equalize(&mut self) {
        fn count<I>(node: &mut SplitNode<I>, parent: Option<Axis>) -> usize {
            let SplitNode::Split {
                axis,
                ratio,
                first,
                second,
            } = node
            else {
                return 1;
            };
            let a = count(first, Some(*axis));
            let b = count(second, Some(*axis));
            *ratio = a as f32 / (a + b) as f32;
            if parent == Some(*axis) { a + b } else { 1 }
        }
        count(self, None);
    }
    fn pair(axis: Axis, ratio: f32, a: Self, b: Self) -> Self {
        Self::Split {
            axis,
            ratio,
            first: Box::new(a),
            second: Box::new(b),
        }
    }
    fn stripe(axis: Axis, mut items: Vec<Self>) -> Self {
        let n = items.len();
        let a = items.remove(0);
        if n == 1 {
            a
        } else {
            Self::pair(axis, 1. / n as f32, a, Self::stripe(axis, items))
        }
    }
    pub fn preset(p: Preset, ids: &[Id]) -> Option<Self> {
        use Preset::*;
        let n = match p {
            Focus => 1,
            Pair(_) => 2,
            Main | Grid2 => 4,
            Grid3 => 9,
        };
        if ids.len() != n || ids.iter().enumerate().any(|(i, id)| ids[..i].contains(id)) {
            return None;
        }
        let leaves = |xs: &[Id]| xs.iter().copied().map(Self::Leaf).collect();
        Some(match p {
            Focus => Self::Leaf(ids[0]),
            Pair(a) => Self::stripe(a, leaves(ids)),
            Main => Self::pair(
                Horizontal,
                0.6,
                Self::Leaf(ids[0]),
                Self::stripe(Vertical, leaves(&ids[1..])),
            ),
            Grid2 | Grid3 => Self::stripe(
                Vertical,
                ids.chunks(if n == 4 { 2 } else { 3 })
                    .map(|row| Self::stripe(Horizontal, leaves(row)))
                    .collect(),
            ),
        })
    }
    pub fn contains(&self, id: Id) -> bool {
        match self {
            Self::Leaf(x) => *x == id,
            Self::Split { first, second, .. } => first.contains(id) || second.contains(id),
        }
    }
    fn leaf(&mut self, id: Id) -> Option<&mut Self> {
        match self {
            Self::Split { first, second, .. } => first.leaf(id).or_else(|| second.leaf(id)),
            _ => self.contains(id).then_some(self),
        }
    }
    pub fn split(&mut self, id: Id, new: Id, a: Axis) -> bool {
        if self.contains(new) {
            return false;
        }
        let Some(node) = self.leaf(id) else {
            return false;
        };
        *node = Self::pair(a, 0.5, Self::Leaf(id), Self::Leaf(new));
        true
    }
    pub fn hsplit(&mut self, id: Id, new: Id) -> bool {
        self.split(id, new, Horizontal)
    }
    pub fn vsplit(&mut self, id: Id, new: Id) -> bool {
        self.split(id, new, Vertical)
    }
    pub fn remove(&mut self, id: Id) -> bool {
        let Self::Split { first, second, .. } = self else {
            return false;
        };
        if **first == Self::Leaf(id) {
            *self = (**second).clone()
        } else if **second == Self::Leaf(id) {
            *self = (**first).clone()
        } else {
            return first.remove(id) || second.remove(id);
        }
        true
    }
    pub fn swap(&mut self, a: Id, b: Id) -> bool {
        fn visit<Id: Copy + Eq>(t: &mut SplitNode<Id>, a: Id, b: Id) {
            match t {
                SplitNode::Leaf(x) => {
                    if *x == a {
                        *x = b
                    } else if *x == b {
                        *x = a
                    }
                }
                SplitNode::Split { first, second, .. } => {
                    visit(first, a, b);
                    visit(second, a, b)
                }
            }
        }
        if a == b || !self.contains(a) || !self.contains(b) {
            return false;
        }
        visit(self, a, b);
        true
    }
}

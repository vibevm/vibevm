#![deny(unsafe_code)]
//! Cell geometry. Horizontal divides the width; dividers occupy one cell.
use std::collections::VecDeque;
pub type PaneId = u64;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Horizontal,
    Vertical,
}
#[derive(Clone, Debug, PartialEq)]
pub enum SplitNode {
    Leaf(PaneId),
    Split {
        axis: Axis,
        ratio: f32,
        first: Box<Self>,
        second: Box<Self>,
    },
}
#[derive(Clone, Copy, Debug)]
pub enum Preset {
    Focus,
    Pair(Axis),
    Main,
    Grid2,
    Grid3,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}
#[derive(Default, Debug)]
pub struct Geometry {
    pub panes: Vec<(PaneId, Rect)>,
    pub dividers: Vec<Divider>,
}
#[derive(Debug)]
pub struct Divider {
    pub bounds: Rect,
    path: Vec<bool>,
    origin: u32,
    span: u32,
    min: u32,
    max: u32,
    axis: Axis,
}
impl Geometry {
    pub fn hit(&self, x: u32, y: u32) -> Option<&Divider> {
        self.dividers.iter().find(|d| {
            let r = d.bounds;
            x >= r.x && y >= r.y && x - r.x < r.width && y - r.y < r.height
        })
    }
}
use Axis::*;
impl SplitNode {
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
    pub fn preset(p: Preset, ids: &[PaneId]) -> Option<Self> {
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
        let leaves = |xs: &[PaneId]| xs.iter().copied().map(Self::Leaf).collect();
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
    fn contains(&self, id: PaneId) -> bool {
        match self {
            Self::Leaf(x) => *x == id,
            Self::Split { first, second, .. } => first.contains(id) || second.contains(id),
        }
    }
    fn leaf(&mut self, id: PaneId) -> Option<&mut Self> {
        match self {
            Self::Split { first, second, .. } => first.leaf(id).or_else(|| second.leaf(id)),
            _ => self.contains(id).then_some(self),
        }
    }
    fn split(&mut self, id: PaneId, new: PaneId, a: Axis) -> bool {
        if self.contains(new) {
            return false;
        }
        let Some(node) = self.leaf(id) else {
            return false;
        };
        *node = Self::pair(a, 0.5, Self::Leaf(id), Self::Leaf(new));
        true
    }
    pub fn hsplit(&mut self, id: PaneId, new: PaneId) -> bool {
        self.split(id, new, Horizontal)
    }
    pub fn vsplit(&mut self, id: PaneId, new: PaneId) -> bool {
        self.split(id, new, Vertical)
    }
    pub fn remove(&mut self, id: PaneId) -> bool {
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
    pub fn swap(&mut self, a: PaneId, b: PaneId) -> bool {
        fn visit(t: &mut SplitNode, a: PaneId, b: PaneId) {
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
    fn minimum(&self, a: Axis, m: u32) -> u32 {
        match self {
            Self::Leaf(_) => m.max(1),
            Self::Split {
                axis,
                first,
                second,
                ..
            } => {
                let (x, y) = (first.minimum(a, m), second.minimum(a, m));
                if a == *axis {
                    x.saturating_add(y).saturating_add(1)
                } else {
                    x.max(y)
                }
            }
        }
    }
    /// Refuse undrawable layouts rather than emitting overlapping or zero-sized panes.
    pub fn geometry(&self, r: Rect, min: (u32, u32)) -> Option<Geometry> {
        r.x.checked_add(r.width)?;
        r.y.checked_add(r.height)?;
        if r.width < self.minimum(Horizontal, min.0) || r.height < self.minimum(Vertical, min.1) {
            return None;
        }
        let mut out = Geometry::default();
        self.draw(r, min, &mut vec![], &mut out);
        Some(out)
    }
    fn draw(&self, r: Rect, m: (u32, u32), path: &mut Vec<bool>, out: &mut Geometry) {
        match self {
            Self::Leaf(id) => out.panes.push((*id, r)),
            Self::Split {
                axis,
                ratio,
                first,
                second,
            } => {
                let (origin, span, size) = match axis {
                    Horizontal => (r.x, r.width - 1, m.0),
                    Vertical => (r.y, r.height - 1, m.1),
                };
                let min = first.minimum(*axis, size);
                let max = span - second.minimum(*axis, size);
                let cut = ((span as f32 * ratio).round() as u32).clamp(min, max);
                let rect = |start, len| match axis {
                    Horizontal => Rect {
                        x: r.x + start,
                        width: len,
                        ..r
                    },
                    Vertical => Rect {
                        y: r.y + start,
                        height: len,
                        ..r
                    },
                };
                out.dividers.push(Divider {
                    bounds: rect(cut, 1),
                    origin,
                    span,
                    min,
                    max,
                    path: path.clone(),
                    axis: *axis,
                });
                path.push(false);
                first.draw(rect(0, cut), m, path, out);
                path.pop();
                path.push(true);
                second.draw(rect(cut + 1, span - cut), m, path, out);
                path.pop();
            }
        }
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
        *ratio = pos.saturating_sub(d.origin).clamp(d.min, d.max) as f32 / d.span as f32;
        true
    }
}
#[derive(Clone, PartialEq)]
struct State {
    tree: SplitNode,
    zoom: Option<PaneId>,
}
pub struct Layout {
    state: State,
    past: VecDeque<State>,
    future: Vec<State>,
    limit: usize,
}
impl Layout {
    pub fn new(tree: SplitNode, limit: usize) -> Self {
        Self {
            state: State { tree, zoom: None },
            past: VecDeque::new(),
            future: vec![],
            limit,
        }
    }
    pub fn visible(&self) -> SplitNode {
        self.state
            .zoom
            .map(SplitNode::Leaf)
            .unwrap_or_else(|| self.state.tree.clone())
    }
    fn save(&mut self, s: State) {
        if self.state != s {
            self.future.clear();
            self.past.push_back(std::mem::replace(&mut self.state, s));
            if self.past.len() > self.limit {
                self.past.pop_front();
            }
        }
    }
    pub fn edit(&mut self, f: impl FnOnce(&mut SplitNode) -> bool) -> bool {
        let mut s = self.state.clone();
        if !f(&mut s.tree) {
            return false;
        }
        s.zoom = None;
        self.save(s);
        true
    }
    pub fn toggle_zoom(&mut self, id: PaneId) -> bool {
        if !self.state.tree.contains(id) {
            return false;
        }
        let mut s = self.state.clone();
        s.zoom = (s.zoom != Some(id)).then_some(id);
        self.save(s);
        true
    }
    pub fn undo(&mut self) -> bool {
        let Some(s) = self.past.pop_back() else {
            return false;
        };
        self.future.push(std::mem::replace(&mut self.state, s));
        true
    }
    pub fn redo(&mut self) -> bool {
        let Some(s) = self.future.pop() else {
            return false;
        };
        self.past.push_back(std::mem::replace(&mut self.state, s));
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    const R: Rect = Rect {
        x: 2,
        y: 3,
        width: 101,
        height: 50,
    };
    #[test]
    fn presets() {
        for (p, n) in [
            (Preset::Focus, 1),
            (Preset::Pair(Horizontal), 2),
            (Preset::Pair(Vertical), 2),
            (Preset::Main, 4),
            (Preset::Grid2, 4),
            (Preset::Grid3, 9),
        ] {
            let t = SplitNode::preset(p, &(0..n).collect::<Vec<_>>()).unwrap();
            let g = t.geometry(R, (5, 3)).unwrap();
            assert_eq!(g.panes.len(), n as usize);
            assert_eq!(g.dividers.len() + 1, g.panes.len());
            let area = |r: Rect| r.width * r.height;
            assert_eq!(
                area(R),
                g.panes.iter().map(|p| area(p.1)).sum::<u32>()
                    + g.dividers.iter().map(|d| area(d.bounds)).sum::<u32>()
            );
            assert!(t.geometry(R, (102, 1)).is_none());
        }
    }
    #[test]
    fn drag_nested() {
        let mut t = SplitNode::Leaf(1);
        assert!(t.vsplit(1, 2));
        assert!(t.hsplit(2, 3));
        assert!(!t.hsplit(1, 3));
        let g = t.geometry(R, (10, 5)).unwrap();
        assert!(g.hit(2, 4).is_none());
        let d = g.hit(52, 50).unwrap();
        for (x, w) in [(0, 10), (200, 90)] {
            assert!(t.drag(d, x, 0));
            assert_eq!(t.geometry(R, (10, 5)).unwrap().panes[1].1.width, w)
        }
        assert!(t.swap(1, 3));
        assert!(t.remove(2));
        assert!(t.remove(1));
        assert_eq!(t, SplitNode::Leaf(3));
        assert!(!t.remove(3));
    }
    #[test]
    fn bounded_history() {
        let mut l = Layout::new(SplitNode::Leaf(1), 2);
        assert!(l.edit(|t| t.hsplit(1, 2)));
        l.toggle_zoom(2);
        assert_eq!(l.visible(), SplitNode::Leaf(2));
        l.toggle_zoom(2);
        assert!(l.undo() && l.undo() && !l.undo());
        assert!(l.redo());
        assert!(l.edit(|t| t.remove(2)));
        assert!(!l.redo() && !l.toggle_zoom(2));
    }
}

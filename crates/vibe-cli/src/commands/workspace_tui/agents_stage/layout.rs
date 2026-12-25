#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A15-stage-panes#tree");
use ratatui_core::layout::Rect;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use vibe_agents::sets::SetMember;
use vibe_mux::wm;
use wm::split::{
    Axis as Dir, Direction, Divider, DividerMode, Geometry, Preset as Mode, SplitNode, TiledPolicy,
    WideRect,
};
pub type SlotId = u32;
type Node = SplitNode<SlotId>;
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[rustfmt::skip]
pub enum Axis { Across, Down }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[rustfmt::skip]
pub enum Tree {
    Leaf(SlotId),
    Split { dir: Axis, ratio: f32, a: Box<Tree>, b: Box<Tree> },
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[rustfmt::skip]
pub enum Preset { Focus, Pair(Option<Axis>), Main(u8), Grid(u8), Custom }
use Axis::*;
use Tree::*;
#[rustfmt::skip]
fn axis(r: Rect) -> Dir { if r.width >= 160 { Dir::Horizontal } else { Dir::Vertical } }
fn rect(r: WideRect) -> Rect {
    Rect::new(r.x as u16, r.y as u16, r.width as u16, r.height as u16)
}
fn area(r: Rect) -> wm::Rect {
    wm::Rect::new(r.x, r.y, r.width, r.height)
}
fn policy(n: Node) -> TiledPolicy<SlotId> {
    let mut p = TiledPolicy::new(n, DividerMode::Borderless);
    p.minimum = wm::Size { cols: 40, rows: 8 };
    p
}
#[rustfmt::skip]
impl Axis {
    fn mux(self) -> Dir { if self == Across { Dir::Horizontal } else { Dir::Vertical } }
}
#[rustfmt::skip]
impl Preset {
    pub fn compile(self, r: Rect) -> Option<Tree> {
        let node = match self {
            Self::Focus => Node::Leaf(1),
            Self::Pair(a) => Node::preset(Mode::Pair(a.map_or(axis(r), Axis::mux)), &[1, 2])?,
            Self::Grid(2) => Node::preset(Mode::Grid2, &[1, 2, 3, 4])?,
            Self::Grid(3) if r.width >= 180 && r.height >= 48 =>
                Node::preset(Mode::Grid3, &[1, 2, 3, 4, 5, 6, 7, 8, 9])?,
            // Stage Main has a variable sidebar and a two-thirds primary pane.
            Self::Main(n @ 1..=3) => {
                let mut main = Node::preset(Mode::Main, &[1, 2, 3, 4])?;
                for i in u32::from(n) + 2..=4 { main.remove(i); }
                main.equalize();
                if let Node::Split { ratio, .. } = &mut main { *ratio = 2. / 3.; }
                main
            }
            _ => return None,
        };
        let p = policy(node);
        p.geometry(area(r))?;
        Some(Tree::stored(p.tree()))
    }
}
// Keep the stage wire names and its 10–90% persistence limits outside the WM.
#[rustfmt::skip]
impl Tree {
    fn stored(node: &Node) -> Self {
        match node {
            Node::Leaf(i) => Leaf(*i),
            Node::Split { axis, ratio, first, second } => Split {
                dir: if *axis == Dir::Horizontal { Across } else { Down },
                ratio: ratio.clamp(0.1, 0.9),
                a: Box::new(Self::stored(first)), b: Box::new(Self::stored(second)),
            },
        }
    }
    fn mux(&self) -> Node {
        match self {
            Leaf(i) => Node::Leaf(*i),
            Split { dir, ratio, a, b } => Node::Split {
                axis: dir.mux(), ratio: *ratio, first: Box::new(a.mux()), second: Box::new(b.mux()),
            },
        }
    }
    fn validate(&mut self, ids: &mut Vec<SlotId>, depth: u8) -> bool {
        if depth > 64 { return false; }
        match self {
            Leaf(i) if ids.contains(i) => false,
            Leaf(i) => { ids.push(*i); true }
            Split { ratio, a, b, .. } => {
                *ratio = ratio.clamp(0.1, 0.9);
                ratio.is_finite() && a.validate(ids, depth + 1) && b.validate(ids, depth + 1)
            }
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[rustfmt::skip]
pub struct View {
    pub tree: Tree, pub preset: Preset, pub focus: SlotId,
    pub slots: BTreeMap<SlotId, SetMember>, previous: Option<SetMember>, zoom: Vec<SlotId>,
}
#[rustfmt::skip]
impl Default for View {
    fn default() -> Self {
        Self { tree: Leaf(1), preset: Preset::Focus, focus: 1,
            slots: BTreeMap::new(), previous: None, zoom: vec![] }
    }
}
#[derive(Clone)]
#[rustfmt::skip]
pub struct DividerHit { pub rect: Rect }
#[rustfmt::skip]
struct Drag { hit: Divider, original: View }
#[rustfmt::skip]
pub struct Layout {
    pub dividers: Vec<DividerHit>, drag: Option<Drag>, pub toggle: Rect, pub framed: bool,
    pub view: View, pub area: Rect, pub rail: bool, pub recent: Vec<SetMember>,
    undo: VecDeque<View>, redo: Vec<View>,
}
#[rustfmt::skip]
impl Default for Layout {
    fn default() -> Self {
        Self { dividers: vec![], drag: None, toggle: Rect::default(), framed: false, view: View::default(),
            area: Rect::default(), rail: true, recent: vec![], undo: VecDeque::new(), redo: vec![] }
    }
}
#[rustfmt::skip]
impl Layout {
    fn change(&mut self, f: impl FnOnce(&mut View)) {
        let old = self.view.clone();
        f(&mut self.view);
        if old != self.view {
            self.undo.push_back(old);
            if self.undo.len() > 30 { self.undo.pop_front(); }
            self.redo.clear();
        }
    }
    pub fn restore(&mut self, mut view: View, live: &std::collections::BTreeSet<SetMember>) {
        let mut ids = vec![];
        if !view.tree.validate(&mut ids, 0) { return; }
        view.slots.retain(|i, id| ids.contains(i) && live.contains(id));
        view.previous = None; view.zoom.clear();
        if !view.slots.contains_key(&view.focus) {
            view.focus = view.slots.keys().next().copied().unwrap_or(ids[0]);
        }
        self.view = view;
    }
    pub fn history(&mut self, redo: bool) {
        if redo {
            if let Some(v) = self.redo.pop() { self.undo.push_back(std::mem::replace(&mut self.view, v)); }
        } else if let Some(v) = self.undo.pop_back() {
            self.redo.push(std::mem::replace(&mut self.view, v));
        }
    }
    pub fn apply(&mut self, mut tree: Tree, preset: Preset) -> bool {
        let mut ids = vec![];
        if !tree.validate(&mut ids, 0) { return false; }
        self.change(|v| {
            let old = v.slots.get(&v.focus).cloned();
            v.tree = tree; v.preset = preset; v.zoom.clear();
            v.slots.retain(|i, _| ids.contains(i));
            if !ids.contains(&v.focus) {
                v.focus = ids[0];
                if let Some(m) = old { v.previous = v.slots.insert(v.focus, m); }
            }
        });
        true
    }
    pub fn preset(&mut self, p: Preset) -> bool { p.compile(self.area).is_some_and(|t| self.apply(t, p)) }
    pub fn cycle(&mut self) {
        use Preset::*;
        let start = match self.view.preset { Focus => 1, Pair(_) => 2, Main(_) => 3, _ => 0 };
        for p in [Focus, Pair(None), Main(3), Grid(2), Focus].into_iter().skip(start) {
            if self.preset(p) { break; }
        }
    }
    fn visible(&self) -> Node {
        if self.zoomed() { return Node::Leaf(self.view.focus); }
        let mut node = self.view.tree.mux();
        if let (Preset::Pair(None), Node::Split { axis: dir, .. }) = (self.view.preset, &mut node) {
            *dir = axis(self.area);
        }
        node
    }
    fn projection(&self) -> Geometry<SlotId> { policy(self.visible()).geometry(area(self.area)).unwrap_or_default() }
    fn cells(&self, g: Geometry<SlotId>) -> Vec<(SlotId, Rect)> {
        if g.panes.is_empty() { return vec![(self.view.focus, self.area)]; }
        g.panes.into_iter().map(|(i, r)| (i, rect(r))).collect()
    }
    pub fn geometry(&self) -> Vec<(SlotId, Rect)> {
        let mut cells = self.cells(self.projection());
        if self.framed {
            for (_, r) in &mut cells {
                r.x = r.x.saturating_add(2);
                r.width = r.width.saturating_sub(4);
                r.height = r.height.saturating_sub(1);
            }
        }
        cells
    }
    pub fn render_cells(&mut self) -> Vec<(SlotId, Rect)> {
        let g = self.projection();
        self.dividers = g.dividers.iter().map(|d| DividerHit { rect: rect(d.bounds) }).collect();
        self.cells(g)
    }
    pub fn grab(&mut self, x: u16, y: u16) -> bool {
        let g = self.projection();
        let Some(bounds) = g.hit(x.into(), y.into()).map(|d| d.bounds) else { return false; };
        if !self.dividers.iter().any(|d| d.rect == rect(bounds)) { return false; }
        let hit = g.dividers.into_iter().find(|d| d.bounds == bounds).unwrap();
        self.drag = Some(Drag { hit, original: self.view.clone() });
        true
    }
    pub fn drag(&mut self, x: u16, y: u16) -> bool {
        let Some(d) = &self.drag else { return false; };
        let mut node = self.visible();
        if node.drag(&d.hit, x.into(), y.into()) {
            self.view.tree = Tree::stored(&node); self.view.preset = Preset::Custom;
        }
        true
    }
    pub fn release(&mut self) -> bool {
        let Some(drag) = self.drag.take() else { return false; };
        let resized = std::mem::replace(&mut self.view, drag.original);
        self.change(|v| *v = resized);
        true
    }
    pub fn resize(&mut self, step: f32) {
        let (g, mut node) = (self.projection(), self.visible());
        // WM dividers are preorder. Skip a whole sibling by its leaf count minus one.
        let (mut parent, mut index) = (&node, 0);
        while let Node::Split { axis, first, second, .. } = parent {
            let left = first.contains(self.view.focus);
            let target = if left { first } else { second };
            if matches!(**target, Node::Leaf(_)) {
                let Some(d) = g.dividers.get(index) else { return; };
                let panes = g.panes.iter().filter(|(i, _)| parent.contains(*i));
                let Some(r) = panes.map(|p| rect(p.1)).reduce(Rect::union) else { return; };
                let (cut, span) = if *axis == Dir::Horizontal { (d.bounds.x, r.width) }
                                  else { (d.bounds.y, r.height) };
                let delta = (step * f32::from(span)).round();
                let pos = (cut as f32 + if left { delta } else { -delta }) as u32;
                node.drag(d, pos, pos);
                self.change(|v| { v.tree = Tree::stored(&node); v.preset = Preset::Custom; });
                return;
            }
            index += if left { 1 } else { g.panes.iter().filter(|p| first.contains(p.0)).count() };
            parent = target;
        }
    }
    pub fn equalize(&mut self) {
        let mut node = self.view.tree.mux();
        node.equalize();
        self.change(|v| v.tree = Tree::stored(&node));
    }
    pub fn zoomed(&self) -> bool { !self.view.zoom.is_empty() }
    pub fn zoom(&mut self, exit: bool) {
        self.change(|v| {
            if exit || v.zoom.last() == Some(&v.focus) {
                v.zoom.pop();
                if let Some(i) = v.zoom.last() { v.focus = *i; }
            } else { v.zoom.push(v.focus); }
        })
    }
    pub fn current(&self) -> Option<&SetMember> { self.view.slots.get(&self.view.focus) }
    pub fn focus(&mut self, i: SlotId) {
        if !self.view.tree.mux().contains(i) { return; }
        self.view.focus = i; self.rail = false;
        if let Some(m) = self.current().cloned() {
            self.recent.retain(|x| *x != m);
            self.recent.insert(0, m);
        }
    }
    pub fn place(&mut self, i: SlotId, m: SetMember) {
        if !self.view.tree.mux().contains(i) { return; }
        self.change(|v| {
            let src = v.slots.iter().find(|(_, x)| **x == m).map(|(i, _)| *i);
            if let Some(j) = src { v.slots.remove(&j); }
            if let Some(old) = v.slots.insert(i, m) {
                if let Some(j) = src { v.slots.insert(j, old); } else { v.previous = Some(old); }
            }
            v.focus = i;
        });
        self.focus(i)
    }
    pub fn remove(&mut self, alive: impl Fn(&SetMember) -> bool) {
        let (cells, i) = (self.geometry(), self.view.focus);
        let Some(&(_, r)) = cells.iter().find(|p| p.0 == i) else { return; };
        let next = cells.into_iter().filter(|(j, _)| *j != i && self.view.slots.contains_key(j))
            .min_by_key(|(_, s)| distance(r, *s)).map(|p| p.0);
        self.change(|v| {
            if v.slots.remove(&i).is_none() { return; }
            v.zoom.clear();
            if v.preset == Preset::Focus {
                if let Some(m) = v.previous.take().filter(alive) { v.slots.insert(i, m); }
            } else if let Some(j) = next { v.focus = j; }
        })
    }
    pub fn direction(&mut self, dx: i32, dy: i32) {
        use Direction::{Down as Below, Left, Right, Up};
        let dir = match (dx, dy) { (-1, _) => Left, (1, _) => Right, (_, -1) => Up, _ => Below };
        if let Some(i) = policy(self.visible()).directional_focus(area(self.area), self.view.focus, dir) {
            self.focus(i)
        } else if dx < 0 { self.rail = true; }
    }
}
fn distance(a: Rect, b: Rect) -> (u16, u32) {
    let gap = |x: u16, y: u16| x.saturating_sub(y);
    (
        gap(a.x, b.right()) + gap(b.x, a.right()) + gap(a.y, b.bottom()) + gap(b.y, a.bottom()),
        (a.x as u32 + a.right() as u32).abs_diff(b.x as u32 + b.right() as u32)
            + (a.y as u32 + a.bottom() as u32).abs_diff(b.y as u32 + b.bottom() as u32),
    )
}
#[cfg(test)]
#[rustfmt::skip]
mod tests {
    use super::*;
    #[test]
    fn delegates_to_vibe_mux_wm_split_node() {
        let mut l = Layout { area: Rect::new(7, 3, 161, 49), ..Default::default() };
        assert!(l.preset(Preset::Grid(2)));
        let n = Node::preset(Mode::Grid2, &[1, 2, 3, 4]).unwrap();
        let r = WideRect { x: 7, y: 3, width: 161, height: 49 };
        let g = n.geometry_with_dividers(r, (40, 8), 0).unwrap();
        assert_eq!(l.render_cells(), g.panes.into_iter().map(|(i, r)| (i, rect(r))).collect::<Vec<_>>());
    }
}
#[test]
#[rustfmt::skip]
fn bounds_and_undo() {
    let mut l = Layout { area: Rect::new(0, 0, 180, 48), ..Default::default() };
    assert!(l.preset(Preset::Grid(3)));
    assert!(l.geometry().iter().all(|(_, r)| r.width == 60 && r.height == 16));
    l.area.width = 179;
    assert!(!l.preset(Preset::Grid(3)));
    l.zoom(false); l.focus(2); l.zoom(false); l.zoom(true);
    assert_eq!(l.view.focus, 1);
    l.zoom(true);
    for _ in 0..40 { l.cycle() }
    assert_eq!(l.undo.len(), 30);
    let v = l.view.clone();
    l.history(false); l.history(true);
    assert_eq!(v, l.view)
}
#[test]
#[rustfmt::skip]
fn first_step_moves_divider() {
    let mut l = Layout { area: Rect::new(35, 0, 85, 32), ..Default::default() };
    assert!(l.preset(Preset::Main(2)));
    let x = l.geometry()[1].1.x; l.resize(-0.05);
    assert!(l.geometry()[1].1.x < x);
}

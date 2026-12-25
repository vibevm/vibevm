#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A15-stage-panes#tree");
use ratatui_core::layout::Rect;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use vibe_agents::sets::SetMember;
pub type SlotId = u32;
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Axis {
    Across,
    Down,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Tree {
    Leaf(SlotId),
    Split {
        dir: Axis,
        ratio: f32,
        a: Box<Tree>,
        b: Box<Tree>,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Preset {
    Focus,
    Pair(Option<Axis>),
    Main(u8),
    Grid(u8),
    Custom,
}
use Axis::*;
use Tree::*;
fn split(dir: Axis, ratio: f32, a: Tree, b: Tree) -> Tree {
    Split {
        dir,
        ratio,
        a: Box::new(a),
        b: Box::new(b),
    }
}
fn strip(dir: Axis, mut items: VecDeque<Tree>) -> Tree {
    let ratio = 1.0 / items.len() as f32;
    let a = items.pop_front().unwrap();
    if items.is_empty() {
        a
    } else {
        split(dir, ratio, a, strip(dir, items))
    }
}
impl Preset {
    pub fn compile(self, r: Rect) -> Option<Tree> {
        let t = match self {
            Self::Focus => Leaf(1),
            Self::Pair(axis) => split(
                axis.unwrap_or(if r.width >= 160 { Across } else { Down }),
                0.5,
                Leaf(1),
                Leaf(2),
            ),
            Self::Main(n @ 1..=3) => split(
                Across,
                2. / 3.,
                Leaf(1),
                strip(Down, (2..=n as u32 + 1).map(Leaf).collect()),
            ),
            Self::Grid(n @ 2..=3) if n == 2 || (r.width >= 180 && r.height >= 48) => {
                let n = n as u32;
                strip(
                    Down,
                    (0..n)
                        .map(|row| strip(Across, (1..=n).map(|i| Leaf(row * n + i)).collect()))
                        .collect(),
                )
            }
            _ => return None,
        };
        let (w, h) = t.min();
        (w <= r.width && h <= r.height).then_some(t)
    }
}
impl Tree {
    fn min(&self) -> (u16, u16) {
        match self {
            Leaf(_) => (28, 8),
            Split { dir, a, b, .. } => {
                let (w, h) = a.min();
                let (x, y) = b.min();
                match dir {
                    Across => (w.saturating_add(x), h.max(y)),
                    Down => (w.max(x), h.saturating_add(y)),
                }
            }
        }
    }
    fn contains(&self, id: SlotId) -> bool {
        match self {
            Leaf(i) => *i == id,
            Split { a, b, .. } => a.contains(id) || b.contains(id),
        }
    }
    fn validate(&mut self, ids: &mut Vec<SlotId>, depth: u8) -> bool {
        if depth > 64 {
            return false;
        }
        match self {
            Leaf(i) => {
                if ids.contains(i) {
                    return false;
                }
                ids.push(*i);
                true
            }
            Split { ratio, a, b, .. } => {
                *ratio = ratio.clamp(0.1, 0.9);
                ratio.is_finite() && a.validate(ids, depth + 1) && b.validate(ids, depth + 1)
            }
        }
    }
    fn equalize(&mut self, parent: Option<Axis>) -> usize {
        match self {
            Leaf(_) => 1,
            Split { dir, ratio, a, b } => {
                let n = a.equalize(Some(*dir));
                let m = b.equalize(Some(*dir));
                *ratio = (n as f32 / (m + n) as f32).clamp(0.1, 0.9);
                if parent == Some(*dir) { n + m } else { 1 }
            }
        }
    }
    fn resize(&mut self, id: SlotId, step: f32, area: Rect) -> bool {
        let Split { dir, a, b, ratio } = self else {
            return false;
        };
        let across = *dir == Across;
        let len = if across { area.width } else { area.height };
        let min = |t: &Tree| if across { t.min().0 } else { t.min().1 };
        let (lo, hi) = (min(a), len - min(b));
        let pos = ((len as f32 * *ratio).round() as u16).clamp(lo, hi);
        let first = a.contains(id);
        let size = if first { pos } else { len - pos };
        let mut child = area;
        if across {
            child.width = size
        } else {
            child.height = size
        }
        if !(if first { a } else { b }).resize(id, step, child) {
            let delta = (step * len as f32).round();
            *ratio = ((pos as f32 + if first { delta } else { -delta })
                .clamp(lo as f32, hi as f32)
                / len as f32)
                .clamp(0.1, 0.9);
        }
        true
    }
    fn draw(
        &self,
        r: Rect,
        out: &mut Vec<(SlotId, Rect)>,
        hits: &mut Vec<DividerHit>,
        path: &mut Vec<bool>,
    ) {
        match self {
            Leaf(i) => out.push((*i, r)),
            Split { dir, ratio, a, b } => {
                let across = *dir == Across;
                let len = if across { r.width } else { r.height };
                let min = |t: &Tree| if across { t.min().0 } else { t.min().1 };
                let n = ((len as f32 * ratio).floor() as u16).clamp(min(a), len - min(b));
                let (mut x, mut y) = (r, r);
                if across {
                    x.width = n;
                    y.x += n;
                    y.width -= n
                } else {
                    x.height = n;
                    y.y += n;
                    y.height -= n
                }
                hits.push(DividerHit {
                    axis: *dir,
                    rect: if across {
                        Rect::new(y.x - 1, r.y, 1, r.height)
                    } else {
                        Rect::new(r.x, y.y - 1, r.width, 1)
                    },
                    split_path: path.clone(),
                    parent: r,
                    lo: min(a),
                    hi: len - min(b),
                });
                path.push(false);
                a.draw(x, out, hits, path);
                path.pop();
                path.push(true);
                b.draw(y, out, hits, path);
                path.pop();
            }
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct View {
    pub tree: Tree,
    pub preset: Preset,
    pub focus: SlotId,
    pub slots: BTreeMap<SlotId, SetMember>,
    previous: Option<SetMember>,
    zoom: Vec<SlotId>,
}
impl Default for View {
    fn default() -> Self {
        Self {
            tree: Leaf(1),
            preset: Preset::Focus,
            focus: 1,
            slots: Default::default(),
            previous: None,
            zoom: vec![],
        }
    }
}
#[derive(Clone)]
pub struct DividerHit {
    axis: Axis,
    pub rect: Rect,
    split_path: Vec<bool>,
    parent: Rect,
    lo: u16,
    hi: u16,
}
struct Drag {
    hit: DividerHit,
    original: View,
}
pub struct Layout {
    pub dividers: Vec<DividerHit>,
    drag: Option<Drag>,
    pub toggle: Rect,
    pub framed: bool,
    pub view: View,
    pub area: Rect,
    pub rail: bool,
    pub recent: Vec<SetMember>,
    undo: VecDeque<View>,
    redo: Vec<View>,
}
impl Default for Layout {
    fn default() -> Self {
        Self {
            dividers: vec![],
            drag: None,
            toggle: Rect::default(),
            framed: false,
            view: Default::default(),
            area: Default::default(),
            rail: true,
            recent: vec![],
            undo: Default::default(),
            redo: vec![],
        }
    }
}
impl Layout {
    fn change(&mut self, f: impl FnOnce(&mut View)) {
        let old = self.view.clone();
        f(&mut self.view);
        if old != self.view {
            self.undo.push_back(old);
            if self.undo.len() > 30 {
                self.undo.pop_front();
            }
            self.redo.clear();
        }
    }
    pub fn restore(&mut self, mut view: View, live: &std::collections::BTreeSet<SetMember>) {
        let mut slots = vec![];
        if !view.tree.validate(&mut slots, 0) {
            return;
        }
        view.slots
            .retain(|i, id| slots.contains(i) && live.contains(id));
        view.previous = None;
        view.zoom.clear();
        if !view.slots.contains_key(&view.focus) {
            view.focus = view.slots.keys().next().copied().unwrap_or(slots[0]);
        }
        self.view = view;
    }
    pub fn history(&mut self, redo: bool) {
        if redo {
            if let Some(v) = self.redo.pop() {
                self.undo.push_back(std::mem::replace(&mut self.view, v))
            }
        } else if let Some(v) = self.undo.pop_back() {
            self.redo.push(std::mem::replace(&mut self.view, v))
        }
    }
    pub fn apply(&mut self, mut tree: Tree, preset: Preset) -> bool {
        let mut ids = vec![];
        if !tree.validate(&mut ids, 0) {
            return false;
        }
        self.change(|v| {
            let old = v.slots.get(&v.focus).cloned();
            v.tree = tree;
            v.preset = preset;
            v.zoom.clear();
            v.slots.retain(|i, _| ids.contains(i));
            if !ids.contains(&v.focus) {
                v.focus = ids[0];
                if let Some(m) = old {
                    v.previous = v.slots.insert(v.focus, m)
                }
            }
        });
        true
    }
    pub fn preset(&mut self, p: Preset) -> bool {
        p.compile(self.area).is_some_and(|t| self.apply(t, p))
    }
    pub fn cycle(&mut self) {
        use Preset::*;
        let start = match self.view.preset {
            Focus => 1,
            Pair(_) => 2,
            Main(_) => 3,
            _ => 0,
        };
        for p in [Focus, Pair(None), Main(3), Grid(2), Focus]
            .into_iter()
            .skip(start)
        {
            if self.preset(p) {
                break;
            }
        }
    }
    pub fn geometry(&self) -> Vec<(SlotId, Rect)> {
        let mut cells = self.cells(&mut vec![]);
        // Input and link scans count a title row but not the border or inset.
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
        let mut hits = vec![];
        let cells = self.cells(&mut hits);
        self.dividers = hits;
        cells
    }
    fn cells(&self, hits: &mut Vec<DividerHit>) -> Vec<(SlotId, Rect)> {
        let mut out = vec![];
        let mut tree = self.view.tree.clone();
        if let (Preset::Pair(None), Split { dir, .. }) = (self.view.preset, &mut tree) {
            *dir = if self.area.width >= 160 { Across } else { Down }
        }
        let (w, h) = tree.min();
        if !self.view.zoom.is_empty() || w > self.area.width || h > self.area.height {
            return vec![(self.view.focus, self.area)];
        }
        tree.draw(self.area, &mut out, hits, &mut vec![]);
        out
    }
    pub fn grab(&mut self, x: u16, y: u16) -> bool {
        let Some(hit) = self
            .dividers
            .iter()
            .find(|h| h.rect.contains((x, y).into()))
        else {
            return false;
        };
        self.drag = Some(Drag {
            hit: hit.clone(),
            original: self.view.clone(),
        });
        true
    }
    pub fn drag(&mut self, x: u16, y: u16) -> bool {
        let Some(Drag { hit, .. }) = &self.drag else {
            return false;
        };
        let mut node = &mut self.view.tree;
        for right in &hit.split_path {
            let Split { a, b, .. } = node else {
                return true;
            };
            node = if *right { b } else { a };
        }
        if let Split { dir, ratio, .. } = node {
            let r = hit.parent;
            let (pos, start, len) = if hit.axis == Across {
                (x, r.x, r.width)
            } else {
                (y, r.y, r.height)
            };
            let n = pos
                .saturating_add(1)
                .saturating_sub(start)
                .clamp(hit.lo, hit.hi);
            *dir = hit.axis;
            *ratio = (n as f32 / len as f32).clamp(0.1, 0.9);
            self.view.preset = Preset::Custom;
        }
        true
    }
    pub fn release(&mut self) -> bool {
        let Some(drag) = self.drag.take() else {
            return false;
        };
        let resized = std::mem::replace(&mut self.view, drag.original);
        self.change(|v| *v = resized);
        true
    }
    pub fn resize(&mut self, step: f32) {
        let area = self.area;
        if self.geometry().len() < 2 {
            return;
        }
        self.change(|v| {
            if let (Preset::Pair(None), Split { dir, .. }) = (v.preset, &mut v.tree) {
                *dir = if area.width >= 160 { Across } else { Down };
            }
            if v.tree.resize(v.focus, step, area) {
                v.preset = Preset::Custom;
            }
        })
    }
    pub fn equalize(&mut self) {
        self.change(|v| {
            v.tree.equalize(None);
        })
    }
    pub fn zoomed(&self) -> bool {
        !self.view.zoom.is_empty()
    }
    pub fn zoom(&mut self, exit: bool) {
        self.change(|v| {
            if exit || v.zoom.last() == Some(&v.focus) {
                v.zoom.pop();
                if let Some(i) = v.zoom.last() {
                    v.focus = *i
                }
            } else {
                v.zoom.push(v.focus)
            }
        })
    }
    pub fn current(&self) -> Option<&SetMember> {
        self.view.slots.get(&self.view.focus)
    }
    pub fn focus(&mut self, i: SlotId) {
        if !self.view.tree.contains(i) {
            return;
        }
        self.view.focus = i;
        self.rail = false;
        if let Some(m) = self.current().cloned() {
            self.recent.retain(|x| *x != m);
            self.recent.insert(0, m)
        }
    }
    pub fn place(&mut self, i: SlotId, m: SetMember) {
        if !self.view.tree.contains(i) {
            return;
        }
        self.change(|v| {
            let src = v.slots.iter().find(|(_, x)| **x == m).map(|(i, _)| *i);
            if let Some(j) = src {
                v.slots.remove(&j);
            }
            if let Some(old) = v.slots.insert(i, m) {
                if let Some(j) = src {
                    v.slots.insert(j, old);
                } else {
                    v.previous = Some(old)
                }
            }
            v.focus = i;
        });
        self.focus(i)
    }
    pub fn remove(&mut self, alive: impl Fn(&SetMember) -> bool) {
        let mut cells = self.geometry();
        let i = self.view.focus;
        let Some((_, r)) = cells.iter().copied().find(|(j, _)| i == *j) else {
            return;
        };
        cells.retain(|(j, _)| *j != i && self.view.slots.contains_key(j));
        let next = cells
            .iter()
            .min_by_key(|(_, s)| distance(r, *s))
            .map(|(i, _)| *i);
        self.change(|v| {
            if v.slots.remove(&i).is_none() {
                return;
            }
            v.zoom.clear();
            if v.preset == Preset::Focus {
                if let Some(m) = v.previous.take().filter(alive) {
                    v.slots.insert(i, m);
                }
            } else if let Some(j) = next {
                v.focus = j
            }
        })
    }
    pub fn direction(&mut self, dx: i32, dy: i32) {
        let cells = self.geometry();
        let Some((_, r)) = cells.iter().find(|(i, _)| *i == self.view.focus) else {
            return;
        };
        let target = cells
            .iter()
            .filter(|(_, s)| match (dx, dy) {
                (-1, _) => s.right() <= r.x,
                (1, _) => r.right() <= s.x,
                (_, -1) => s.bottom() <= r.y,
                _ => r.bottom() <= s.y,
            })
            .min_by_key(|(_, s)| distance(*r, *s));
        if let Some((i, _)) = target {
            self.focus(*i)
        } else if dx < 0 {
            self.rail = true
        }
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
#[test]
fn bounds_and_undo() {
    let mut l = Layout {
        area: Rect::new(0, 0, 180, 48),
        ..Default::default()
    };
    assert!(l.preset(Preset::Grid(3)));
    assert!(
        l.geometry()
            .iter()
            .all(|(_, r)| r.width == 60 && r.height == 16)
    );
    l.area.width = 179;
    assert!(!l.preset(Preset::Grid(3)));
    l.zoom(false);
    l.focus(2);
    l.zoom(false);
    l.zoom(true);
    assert_eq!(l.view.focus, 1);
    l.zoom(true);
    for _ in 0..40 {
        l.cycle()
    }
    assert_eq!(l.undo.len(), 30);
    let v = l.view.clone();
    l.history(false);
    l.history(true);
    assert_eq!(v, l.view)
}
#[test]
fn first_step_moves_divider() {
    let mut l = Layout::default();
    l.area = Rect::new(35, 0, 85, 32);
    assert!(l.preset(Preset::Main(2)));
    let x = l.geometry()[1].1.x;
    l.resize(-0.05);
    assert!(l.geometry()[1].1.x < x);
}

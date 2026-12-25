use super::{
    Size,
    floating::FloatingAnchor,
    grid::{GridPolicy, GridSpec},
    split::{PaneId, SplitNode},
};

pub type WindowId = PaneId;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum SizeClass {
    Wide,
    Regular,
    Compact,
    Tiny,
}
impl SizeClass {
    pub fn from_outer(outer: Size) -> Self {
        match (outer.cols, outer.rows) {
            (0..60, _) | (_, 0..16) => Self::Tiny,
            (60..100, _) => Self::Compact,
            (100..160, _) => Self::Regular,
            _ => Self::Wide,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FloatingEntry {
    pub id: WindowId,
    pub anchor: FloatingAnchor,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DesktopIntention {
    Tiled(SplitNode<WindowId>),
    Grid(GridSpec),
    Floating(Vec<FloatingEntry>),
}

/// Minimization reserves the original position in the intention. Only the
/// projection collapses empty branches, so restores can occur in any order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RestoreAnchor {
    Tiled {
        path: Vec<bool>,
    },
    Grid {
        slot: usize,
    },
    Floating {
        index: usize,
        anchor: FloatingAnchor,
    },
    Overlay(FloatingAnchor),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MinimizedEntry {
    pub id: WindowId,
    pub anchor: RestoreAnchor,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ArrangementIntention {
    pub desktop: DesktopIntention,
    /// Indexed by slot, not by fill order. Empty on non-grid desktops.
    pub grid_windows: Vec<Option<WindowId>>,
    pub floating_overlay: Option<FloatingEntry>,
    pub minimized: Vec<MinimizedEntry>,
    pub zoomed: Option<WindowId>,
}

pub(super) fn leaves(tree: &SplitNode) -> Vec<(WindowId, Vec<bool>)> {
    fn walk(node: &SplitNode, path: &mut Vec<bool>, out: &mut Vec<(WindowId, Vec<bool>)>) {
        match node {
            SplitNode::Leaf(id) => out.push((*id, path.clone())),
            SplitNode::Split { first, second, .. } => {
                for (right, child) in [(false, first), (true, second)] {
                    path.push(right);
                    walk(child, path, out);
                    path.pop();
                }
            }
        }
    }
    let mut out = vec![];
    walk(tree, &mut vec![], &mut out);
    out
}

impl ArrangementIntention {
    pub fn new(desktop: DesktopIntention) -> Self {
        let grid_windows = match &desktop {
            DesktopIntention::Grid(spec) => vec![None; spec.slots.len()],
            _ => vec![],
        };
        Self {
            desktop,
            grid_windows,
            floating_overlay: None,
            minimized: vec![],
            zoomed: None,
        }
    }
    pub fn grid(spec: GridSpec, ids: &[WindowId]) -> Option<Self> {
        let policy = GridPolicy::new(spec, ids)?;
        let mut state = Self::new(DesktopIntention::Grid(policy.spec));
        state.grid_windows = policy.windows;
        Some(state)
    }
    pub fn ids(&self) -> Vec<WindowId> {
        let mut ids: Vec<_> = match &self.desktop {
            DesktopIntention::Tiled(tree) => leaves(tree).into_iter().map(|p| p.0).collect(),
            DesktopIntention::Grid(_) => self.grid_windows.iter().flatten().copied().collect(),
            DesktopIntention::Floating(entries) => entries.iter().map(|e| e.id).collect(),
        };
        if let Some(e) = self.floating_overlay
            && !ids.contains(&e.id)
        {
            ids.push(e.id);
        }
        ids
    }
    pub fn is_minimized(&self, id: WindowId) -> bool {
        self.minimized.iter().any(|e| e.id == id)
    }
    fn anchor(&self, id: WindowId) -> Option<RestoreAnchor> {
        if let Some(e) = self.floating_overlay.filter(|e| e.id == id) {
            return Some(RestoreAnchor::Overlay(e.anchor));
        }
        Some(match &self.desktop {
            DesktopIntention::Tiled(tree) => RestoreAnchor::Tiled {
                path: leaves(tree).into_iter().find(|p| p.0 == id)?.1,
            },
            DesktopIntention::Grid(_) => RestoreAnchor::Grid {
                slot: self.grid_windows.iter().position(|w| *w == Some(id))?,
            },
            DesktopIntention::Floating(entries) => {
                let index = entries.iter().position(|e| e.id == id)?;
                RestoreAnchor::Floating {
                    index,
                    anchor: entries[index].anchor,
                }
            }
        })
    }
    pub fn minimize(&mut self, id: WindowId) -> bool {
        if self.is_minimized(id) {
            return false;
        }
        let Some(anchor) = self.anchor(id) else {
            return false;
        };
        self.minimized.push(MinimizedEntry { id, anchor });
        if self.zoomed == Some(id) {
            self.zoomed = None;
        }
        true
    }
    pub fn restore(&mut self, id: WindowId) -> bool {
        let Some(i) = self.minimized.iter().position(|e| e.id == id) else {
            return false;
        };
        self.minimized.remove(i);
        true
    }
}

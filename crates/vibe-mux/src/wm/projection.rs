use super::{
    ArrangementIntention, DesktopIntention, ExclusiveZones, FloatingEntry, Rect, Size, SizeClass,
    WindowId, WmPolicy,
    grid::GridPolicy,
    intention::leaves,
    split::{DividerMode, SplitNode, TiledPolicy},
    work_area,
};

pub const DEFAULT_MIN_TILE: Size = Size { cols: 20, rows: 4 };

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProjectedTile {
    Window {
        rect: Rect,
        id: WindowId,
        floating: bool,
    },
    Stack {
        rect: Rect,
        tabs: Vec<WindowId>,
        active: WindowId,
    },
}
impl ProjectedTile {
    pub fn rect(&self) -> Rect {
        match self {
            Self::Window { rect, .. } | Self::Stack { rect, .. } => *rect,
        }
    }
    pub fn ids(&self) -> &[WindowId] {
        match self {
            Self::Window { id, .. } => std::slice::from_ref(id),
            Self::Stack { tabs, .. } => tabs,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectionSummary {
    pub size_class: SizeClass,
    /// Number of inactive tabs, not the number of stack containers.
    pub stacked_count: usize,
    pub clamped_floating: bool,
    pub tiny_hidden_count: usize,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameProjection {
    pub work_area: Rect,
    /// Back to front; inactive tabs share their stack's rectangle.
    pub tiles: Vec<ProjectedTile>,
    /// Non-minimized windows suppressed by Tiny, zoom or an exhausted output.
    pub hidden: Vec<WindowId>,
    pub summary: ProjectionSummary,
}
impl FrameProjection {
    fn float(&mut self, entry: FloatingEntry) {
        self.summary.clamped_floating |= entry.anchor.is_clamped(self.work_area);
        self.tiles.push(ProjectedTile::Window {
            rect: super::floating::FloatingPolicy::place(entry, self.work_area),
            id: entry.id,
            floating: true,
        });
    }
    fn single(&mut self, id: WindowId, rect: Rect) {
        self.tiles.push(ProjectedTile::Window {
            rect,
            id,
            floating: false,
        });
    }
    fn stack(&mut self, active: WindowId, tabs: Vec<WindowId>, rect: Rect) {
        self.summary.stacked_count += tabs.len() - 1;
        self.tiles.push(ProjectedTile::Stack { rect, tabs, active });
    }
}

pub fn project(
    state: &ArrangementIntention,
    outer_size: Size,
    zones: ExclusiveZones,
    focused: WindowId,
    min_tile: Size,
) -> FrameProjection {
    let size_class = SizeClass::from_outer(outer_size);
    let area = work_area(Rect::new(0, 0, outer_size.cols, outer_size.rows), zones);
    let mut frame = FrameProjection {
        work_area: area,
        tiles: vec![],
        hidden: vec![],
        summary: ProjectionSummary {
            size_class,
            stacked_count: 0,
            clamped_floating: false,
            tiny_hidden_count: 0,
        },
    };
    let mut live = state.ids();
    live.retain(|&id| !state.is_minimized(id));
    let Some(&first) = live.first() else {
        return frame;
    };
    let focus = if live.contains(&focused) {
        focused
    } else {
        first
    };
    let zoom = state.zoomed.filter(|id| live.contains(id));
    let tiny = size_class == SizeClass::Tiny;
    if area.width == 0 || area.height == 0 || tiny || zoom.is_some() {
        if area.width > 0 && area.height > 0 {
            let active = if tiny { focus } else { zoom.unwrap_or(focus) };
            frame.single(active, area);
            live.retain(|&id| id != active);
        }
        frame.hidden = live;
        if tiny {
            frame.summary.tiny_hidden_count = frame.hidden.len();
        }
        return frame;
    }
    let overlay = state.floating_overlay.filter(|e| !state.is_minimized(e.id));
    if let Some(e) = overlay {
        live.retain(|&id| id != e.id);
    }
    if let Some(&base) = live.first() {
        let active = if live.contains(&focus) { focus } else { base };
        match &state.desktop {
            DesktopIntention::Tiled(tree) => tiled(&mut frame, tree, &live, active, min_tile),
            DesktopIntention::Grid(spec) => {
                let mut windows = state.grid_windows.clone();
                for slot in &mut windows {
                    *slot = slot.filter(|id| live.contains(id));
                }
                let policy = GridPolicy {
                    spec: spec.clone(),
                    windows,
                    focused: Some(focus),
                };
                if let Some(placements) = policy.arrange(area).filter(|p| p.len() == live.len()) {
                    for p in placements {
                        frame.single(p.id, p.rect);
                    }
                } else {
                    frame.stack(active, live, area);
                }
            }
            DesktopIntention::Floating(entries) => {
                for &e in entries {
                    if live.contains(&e.id) {
                        frame.float(e);
                    }
                }
            }
        }
    }
    if let Some(e) = overlay {
        frame.float(e);
    }
    frame
}

/// Distance is the number of split edges via the lowest common ancestor.
/// Stable sorting breaks equal distances by original leaf order.
fn tiled(
    frame: &mut FrameProjection,
    tree: &SplitNode,
    live: &[WindowId],
    focus: WindowId,
    min: Size,
) {
    let area = frame.work_area;
    let mut policy = TiledPolicy::new(tree.clone(), DividerMode::Tiled);
    policy.minimum = Size {
        cols: min.cols.max(1),
        rows: min.rows.max(1),
    };
    let mut paths = leaves(tree);
    paths.retain(|(id, _)| {
        if live.contains(id) {
            return true;
        }
        policy.edit(|t| {
            t.remove(*id);
        });
        false
    });
    let Some((_, focus_path)) = paths.iter().find(|p| p.0 == focus).cloned() else {
        return;
    };
    paths.sort_by_key(|(_, path)| {
        let common = path
            .iter()
            .zip(&focus_path)
            .take_while(|(a, b)| a == b)
            .count();
        path.len() + focus_path.len() - 2 * common
    });
    // The last survivor is the stack host. Removing one more leaf moves
    // the stack inward, never discarding or displacing the focused leaf.
    while let Some(&(host, _)) = paths.last() {
        if let Some(placements) = policy.arrange(area).filter(|ps| {
            ps.iter().all(|p| {
                p.rect.width >= policy.minimum.cols && p.rect.height >= policy.minimum.rows
            })
        }) {
            for p in placements {
                if p.id == host && paths.len() < live.len() {
                    let tabs = live
                        .iter()
                        .copied()
                        .filter(|&id| id == host || !policy.tree().contains(id))
                        .collect();
                    frame.stack(host, tabs, p.rect);
                } else {
                    frame.single(p.id, p.rect);
                }
            }
            return;
        }
        if paths.len() == 1 {
            frame.stack(focus, live.to_vec(), area);
            return;
        }
        paths.pop();
        policy.edit(|t| {
            t.remove(host);
        });
    }
}

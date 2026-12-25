use super::{InputRoute, ShellAction};
use vibe_mux::wm::floating::SnapZone;
use vibe_mux::{
    protocol::{PaneId, WindowId},
    wm::{Rect, WindowPlacement},
};

#[derive(Clone, Copy)]
pub enum LayerHit {
    Overlay(u64),
    Dock(WindowId),
    DesktopDot(u8),
    Tab(WindowId),
}

#[derive(Clone, Copy)]
pub enum WindowHit {
    Red,
    Amber,
    Green,
    Title,
    Pane(PaneId),
    Border(PaneId, PaneId),
}

pub struct WindowGeometry<'a> {
    pub placement: WindowPlacement<WindowId>,
    /// Absolute cell rects, front first (buttons before title, borders before panes).
    pub regions: &'a [(Rect, WindowHit)],
}

pub struct HitMap<'a> {
    pub area: Rect,
    /// Immutable compositor hit regions, front first.
    pub layers: &'a [(Rect, LayerHit)],
    /// WM order, back to front for ties.
    pub windows: &'a [WindowGeometry<'a>],
}

fn contains(r: Rect, x: u16, y: u16) -> bool {
    x >= r.x && y >= r.y && x - r.x < r.width && y - r.y < r.height
}

#[derive(Clone, Copy)]
enum Capture {
    Border(PaneId, PaneId, u16, u16),
    Title(WindowId, u16, u16),
}

#[derive(Default)]
pub struct MouseRouter(Option<Capture>);

impl MouseRouter {
    /// Supply the pane's encoded mouse report, or empty when tracking is off.
    pub fn down(&mut self, map: &HitMap<'_>, x: u16, y: u16, bytes: &[u8]) -> Vec<InputRoute> {
        use InputRoute::*;
        use ShellAction::*;
        self.0 = None;
        if let Some((_, hit)) = map.layers.iter().find(|(r, _)| contains(*r, x, y)) {
            return vec![Shell(match *hit {
                LayerHit::Overlay(layer) => OverlayClick { layer, x, y },
                LayerHit::Dock(id) => DockItem(id),
                LayerHit::Tab(id) => RibbonActionTab(id),
                LayerHit::DesktopDot(n) => SelectDesktop(n),
            })];
        }
        let Some(w) = map
            .windows
            .iter()
            .filter(|w| !w.placement.minimized && contains(w.placement.rect, x, y))
            .max_by_key(|w| w.placement.z_order)
        else {
            return vec![Consumed];
        };
        let p = w.placement;
        let Some((_, hit)) = w.regions.iter().find(|(r, _)| contains(*r, x, y)) else {
            return vec![Consumed];
        };
        let action = match *hit {
            WindowHit::Red => CloseWindow(p.id),
            WindowHit::Amber => Minimize(p.id),
            WindowHit::Green => GreenMenu(p.id),
            WindowHit::Pane(id) => {
                let mut routes = vec![Shell(FocusPane(id))];
                if !bytes.is_empty() {
                    routes.push(PaneBytes(bytes.to_vec()));
                }
                return routes;
            }
            WindowHit::Border(a, b) if !p.floating => {
                self.0 = Some(Capture::Border(a, b, x, y));
                return vec![Consumed];
            }
            WindowHit::Title => {
                if p.floating {
                    self.0 = Some(Capture::Title(p.id, x - p.rect.x, y - p.rect.y));
                }
                FocusPane(PaneId(p.id.0))
            }
            _ => return vec![Consumed],
        };
        vec![Shell(action)]
    }

    /// Border deltas are incremental; floating origins preserve the grab offset.
    pub fn drag(&mut self, area: Rect, x: u16, y: u16) -> InputRoute {
        use ShellAction::*;
        InputRoute::Shell(match self.0 {
            Some(Capture::Border(first, second, px, py)) => {
                self.0 = Some(Capture::Border(first, second, x, y));
                ResizeBorder {
                    first,
                    second,
                    dx: i32::from(x) - i32::from(px),
                    dy: i32::from(y) - i32::from(py),
                }
            }
            Some(Capture::Title(id, ox, oy)) => {
                let at = |band| {
                    SnapZone::at(
                        area,
                        x.clamp(area.x, area.x.saturating_add(area.width.saturating_sub(1))),
                        y.clamp(area.y, area.y.saturating_add(area.height.saturating_sub(1))),
                        band,
                    )
                };
                let edge = match at(2) {
                    corner @ Some(
                        SnapZone::TopLeft
                        | SnapZone::TopRight
                        | SnapZone::BottomLeft
                        | SnapZone::BottomRight,
                    ) => corner,
                    _ => at(1).map(|z| {
                        if z == SnapZone::Top {
                            SnapZone::Full
                        } else {
                            z
                        }
                    }),
                };
                match edge {
                    Some(dir) => Snap(id, dir),
                    None => MoveFloating {
                        window: id,
                        x: x.saturating_sub(ox).max(area.x),
                        y: y.saturating_sub(oy).max(area.y),
                    },
                }
            }
            None => return InputRoute::Consumed,
        })
    }
    pub fn up(&mut self) {
        self.0 = None;
    }
}

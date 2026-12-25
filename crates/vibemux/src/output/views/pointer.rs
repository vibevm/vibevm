#![deny(unsafe_code)]
use super::*;
use crate::{
    compositor::{AnimationState, Compositor, LayerSurface},
    input::{HitMap, InputRoute, LayerHit, MouseRouter, WindowGeometry, WindowHit},
    shell::{desktop::floating, host::ShellState},
};
use std::{collections::BTreeMap, time::Instant};
use vibe_mux::wm::{ProjectedTile, Rect as R, WindowPlacement, floating::SnapZone};
#[derive(Default)]
pub(crate) struct Pointer {
    pub hover: Option<(u16, u16)>,
    pub dock_focus: Option<WindowId>,
    pub submenu: Option<usize>,
    pub(super) move_undo: Vec<super::surface::MoveUndo>,
    pub(super) initial: Option<FrameProjection>,
    pub moving: Option<(PaneId, R)>,
    last_title: Option<(WindowId, Instant)>,
    pub dock_revealed: bool,
    router: MouseRouter,
    pub layers: Vec<(R, LayerHit)>,
    pub ribbon: Vec<(Rect, A)>,
    positions: BTreeMap<u64, R>,
    border: Option<Rect>,
    snap: Option<(WindowId, SnapZone)>,
    dragging: Option<WindowId>,
    pending: Option<(PaneId, bool, i32)>,
    pub released: Option<(PaneId, R)>,
    last: Option<wm::Size>,
    hud: Option<(Instant, wm::Size)>,
    pub area: R,
}
fn rect(r: R) -> Rect {
    Rect::new(r.x, r.y, r.width, r.height)
}
fn tile(t: &ProjectedTile) -> (u64, bool) {
    match *t {
        ProjectedTile::Window { id, floating, .. } => (id, floating),
        ProjectedTile::Stack { active, .. } => (active, false),
    }
}
fn regions(t: &ProjectedTile, p: &FrameProjection) -> Vec<(R, WindowHit)> {
    let r = t.rect();
    let (id, float) = tile(t);
    let mut hits = vec![];
    if r.width > 4 && r.height > 3 {
        for (x, button) in [
            (2, WindowHit::Red),
            (4, WindowHit::Amber),
            (6, WindowHit::Green),
        ] {
            if x < r.width - 1 {
                hits.push((R::new(r.x + x, r.y, 1, 1), button));
            }
        }
        hits.push((R::new(r.x, r.y, r.width, 1), WindowHit::Title));
    }
    if !float {
        for other in &p.tiles {
            let (second, f) = tile(other);
            if second == id || f {
                continue;
            }
            let b = other.rect();
            let hit = WindowHit::Border(PaneId(id), PaneId(second));
            let top = r.y.max(b.y);
            let left = r.x.max(b.x);
            if (r.x + r.width..=r.x + r.width + 1).contains(&b.x)
                && top < (r.y + r.height).min(b.y + b.height)
            {
                hits.push((
                    R::new(
                        r.x + r.width - 1,
                        top,
                        1,
                        (r.y + r.height).min(b.y + b.height) - top,
                    ),
                    hit,
                ));
            }
            if (r.y + r.height..=r.y + r.height + 1).contains(&b.y)
                && left < (r.x + r.width).min(b.x + b.width)
            {
                hits.push((
                    R::new(
                        left,
                        r.y + r.height - 1,
                        (r.x + r.width).min(b.x + b.width) - left,
                        1,
                    ),
                    hit,
                ));
            }
        }
    }
    hits.push((r, WindowHit::Pane(PaneId(id))));
    hits
}
impl Pointer {
    pub fn take_motion(&self, key: &mut Option<KeyEvent>) -> (Option<K>, bool) {
        if self.moving.is_some()
            && let Some(k) = key.take()
        {
            return (
                Some(k.code),
                k.modifiers.contains(crate::input::KeyModifiers::SHIFT),
            );
        }
        (None, false)
    }
    pub fn hovered_action(&self) -> Option<&'static str> {
        self.hover.and_then(|(x, y)| {
            self.ribbon.iter().find_map(|(r, action)| match action {
                A::RibbonAction(id) if r.contains((x, y).into()) => Some(*id),
                _ => None,
            })
        })
    }
    pub(super) fn neighbour(p: &FrameProjection, r: R, key: K) -> Option<PaneId> {
        p.tiles
            .iter()
            .filter_map(|t| {
                let (id, floating) = tile(t);
                if floating {
                    return None;
                }
                let b = t.rect();
                let row = r.y.max(b.y) < (r.y + r.height).min(b.y + b.height);
                let col = r.x.max(b.x) < (r.x + r.width).min(b.x + b.width);
                let gap = match key {
                    K::Left if row => r.x.checked_sub(b.x + b.width)?,
                    K::Right if row => b.x.checked_sub(r.x + r.width)?,
                    K::Up if col => r.y.checked_sub(b.y + b.height)?,
                    K::Down if col => b.y.checked_sub(r.y + r.height)?,
                    _ => return None,
                };
                Some((gap, PaneId(id)))
            })
            .min_by_key(|x| x.0)
            .map(|x| x.1)
    }
    pub fn project(&mut self, p: &mut FrameProjection, area: R) {
        self.area = area;
        self.positions
            .retain(|id, _| p.tiles.iter().any(|t| tile(t) == (*id, true)));
        for t in &mut p.tiles {
            if let ProjectedTile::Window {
                id,
                rect: r,
                floating: true,
                ..
            } = t
                && let Some(mut pos) = self.positions.get(id).copied()
            {
                pos.width = pos.width.min(area.width);
                pos.height = pos.height.min(area.height);
                pos.x = pos.x.clamp(area.x, area.x + area.width - pos.width);
                pos.y = pos.y.clamp(area.y, area.y + area.height - pos.height);
                *r = pos;
            }
        }
    }
    fn down(&mut self, p: &FrameProjection, x: u16, y: u16) -> Vec<InputRoute> {
        let regions: Vec<_> = p.tiles.iter().map(|t| regions(t, p)).collect();
        let windows: Vec<_> = p
            .tiles
            .iter()
            .zip(&regions)
            .map(|(t, h)| {
                let (id, floating) = tile(t);
                WindowGeometry {
                    placement: WindowPlacement {
                        id: WindowId(id),
                        rect: t.rect(),
                        z_order: i32::from(floating),
                        floating,
                        minimized: false,
                    },
                    regions: h,
                }
            })
            .collect();
        let top = windows
            .iter()
            .filter(|w| rect(w.placement.rect).contains((x, y).into()))
            .max_by_key(|w| w.placement.z_order)
            .filter(|_| {
                !self
                    .layers
                    .iter()
                    .any(|(r, _)| rect(*r).contains((x, y).into()))
            })
            .and_then(|w| {
                w.regions
                    .iter()
                    .find(|(r, _)| rect(*r).contains((x, y).into()))
                    .map(|(r, h)| (w.placement.id, *r, *h))
            });
        self.border = top.and_then(|(_, r, h)| matches!(h, WindowHit::Border(..)).then(|| rect(r)));
        let last = self.last_title.take();
        if let Some((id, _, WindowHit::Title)) = top {
            if last.is_some_and(|(prev, t)| {
                prev == id && t.elapsed() <= std::time::Duration::from_millis(400)
            }) {
                self.router.up();
                return vec![InputRoute::Shell(A::ZoomPane)];
            }
            self.last_title = Some((id, Instant::now()));
        }
        self.router.down(
            &HitMap {
                area: self.area,
                layers: &self.layers,
                windows: &windows,
            },
            x,
            y,
            &[],
        )
    }
    pub fn snap_rect(&self) -> Option<(Rect, i32)> {
        self.snap.map(|(_, dir)| (rect(dir.preview(self.area)), 1))
    }
    pub fn decorate(
        &mut self,
        d: Display,
        p: &FrameProjection,
        scene: &mut Buffer,
        c: &Compositor,
        reduced: bool,
    ) {
        let size = wm::Size {
            cols: d.width,
            rows: d.height,
        };
        let mut layers = Vec::<LayerSurface>::new();
        if let Some(old) = self.last.replace(size)
            && old != size
        {
            self.hud = Some((Instant::now(), old));
            self.border = None;
            self.snap = None;
            self.pending = None;
            self.dragging = None;
            self.positions.clear();
            self.router.up();
        }
        if let Some((start, old)) = self.hud {
            let elapsed = start.elapsed().as_millis() as u64;
            if elapsed < 900 && d.width >= 20 && d.height >= 5 {
                let animation = AnimationState::new(d.tier, reduced);
                let mut hud = crate::shell::desktop::resize_ui::resize_hud(
                    scene.area, d.tier, d.lang, old, &p.summary,
                );
                hud.rect.y = hud
                    .rect
                    .y
                    .saturating_sub(((1. - animation.progress(elapsed)) * 2.).round() as u16);
                layers.push(hud);
            } else {
                self.hud = None;
            }
        }
        if let Some(border) = self.border {
            layers.push(floating::drag_handle(scene, border, d.tier));
        }
        if let Some((_, dir)) = self.snap {
            let windows = p.tiles.iter().map(|t| rect(t.rect())).collect::<Vec<_>>();
            layers.push(floating::snap_preview_zone(
                scene, self.area, &windows, dir, d.tier, d.lang,
            ));
        }
        if !layers.is_empty() {
            layers.insert(
                0,
                LayerSurface {
                    id: 0,
                    rect: scene.area,
                    cells: scene.clone(),
                    layer: crate::compositor::CompositorLayer::Background,
                    exclusive_zone: Default::default(),
                    opacity_dim: false,
                },
            );
            *scene = c.compose(d.width, d.height, &[], &layers);
        }
        if let Some(id) = self.dragging
            && let Some(t) = p.tiles.iter().find(|t| tile(t) == (id.0, true))
        {
            let r = rect(t.rect()).intersection(scene.area);
            if !r.is_empty() {
                let label = format!(" {}×{} ", r.width, r.height);
                scene.set_stringn(
                    r.x,
                    r.y,
                    label,
                    r.width as usize,
                    vibe_tui_kit::UiTokens::for_tier(d.tier).key_tip,
                );
            }
        }
    }
}
impl Views {
    pub fn pointer_event(
        &mut self,
        event: (u8, u16, u16),
        p: &FrameProjection,
        state: &mut ShellState,
        out: &mut Pending,
        d: Display,
    ) {
        let (kind, x, y) = event;
        if kind == 35 {
            return;
        }
        if kind == 2 {
            self.pointer.router.up();
            self.pointer.border = None;
            if let Some(id) = self.pointer.dragging.take() {
                let moved = self.pointer.positions.remove(&id.0);
                let pos = self
                    .pointer
                    .snap
                    .take()
                    .map(|(_, z)| z.preview(self.pointer.area))
                    .or(moved);
                self.pointer.released = pos.map(|r| (PaneId(id.0), r));
            }
            if let Some((first, vertical, delta)) = self.pointer.pending.take()
                && delta != 0
            {
                let dir = match (vertical, delta > 0) {
                    (true, true) => 'R',
                    (true, false) => 'L',
                    (false, true) => 'D',
                    _ => 'U',
                };
                out.script = Some(format!(
                    "resize-pane -t {first} -{dir} {}",
                    delta.unsigned_abs()
                ));
            }
            return;
        }
        if !self.draft().mouse {
            return;
        }
        if self.modal() {
            if kind == 0
                && self.page == "quick"
                && let Some((target, _)) = self
                    .config
                    .hits
                    .iter()
                    .find(|(_, r)| r.contains((x, y).into()))
            {
                self.setting_click(*target);
            }
            if kind == 0 && self.page == "search" && self.search.scope() == search::Scope::Launch {
                let a = self.search.surface(d.width, d.height, d.tier, d.lang).rect;
                if !a.contains((x, y).into()) {
                    return;
                }
                if self
                    .search
                    .add_favorite_rect(a, d.lang)
                    .is_some_and(|r| r.contains((x - a.x, y - a.y).into()))
                {
                    self.pick_favorite(&[], d.lang);
                } else if self.search.launch_footer_row(a, d.lang) == Some(y - a.y)
                    || (y - a.y == 2 && x - a.x >= a.width.saturating_sub(34))
                {
                    self.filter_click = true;
                }
            }
            return;
        }
        if kind == 0
            && let Some((_, a)) = self
                .pointer
                .ribbon
                .iter()
                .find(|(r, _)| r.contains((x, y).into()))
        {
            let action = match *a {
                A::RibbonAction(id) => crate::shell::desktop::ribbon::command_action(id, d.lang),
                other => other,
            };
            self.action(action, out);
            return;
        }
        if kind == 1 {
            self.pointer.last_title = None;
        }
        let routes = if kind == 0 {
            self.pointer.pending = None;
            self.pointer.down(p, x, y)
        } else {
            vec![self.pointer.router.drag(self.pointer.area, x, y)]
        };
        for route in routes {
            let InputRoute::Shell(a) = route else {
                continue;
            };
            match a {
                A::OverlayClick { layer: 1, .. } => self.action(A::RibbonAction("launch"), out),
                A::OverlayClick { layer: 2, .. } => self.action(A::SearchEverywhere, out),
                A::RibbonActionTab(id) => out.script = Some(format!("select-window -t {id}")),
                A::DockItem(id) => out.script = Some(format!("restore-window -t %{}", id.0)),
                A::FocusPane(id) => out.script = Some(format!("select-pane -t {id}")),
                A::CloseWindow(id) => out.script = Some(format!("kill-pane -t %{}", id.0)),
                A::Minimize(id) => out.script = Some(format!("minimize-window -t %{}", id.0)),
                A::GreenMenu(id) => {
                    out.script = Some(format!("select-pane -t %{}", id.0));
                    state.green_menu = Some(id);
                    state.selected = 0;
                }
                A::Snap(id, dir) => {
                    self.pointer.dragging = Some(id);
                    self.pointer.snap = Some((id, dir));
                }
                A::MoveFloating { window, x, y } => {
                    self.pointer.dragging = Some(window);
                    self.pointer.snap = None;
                    if let Some(t) = p.tiles.iter().find(|t| tile(t).0 == window.0) {
                        let mut r = t.rect();
                        r.x = x;
                        r.y = y;
                        self.pointer.positions.insert(window.0, r);
                    }
                }
                A::ResizeBorder { first, dx, dy, .. } => {
                    if let Some(r) = &mut self.pointer.border {
                        let vertical = r.width == 1;
                        let delta = if vertical {
                            r.x = x;
                            dx
                        } else {
                            r.y = y;
                            dy
                        };
                        self.pointer.pending.get_or_insert((first, vertical, 0)).2 += delta;
                    }
                }
                _ => self.action(a, out),
            }
        }
    }
}

#[test]
fn floating_move_and_resize_only_release_on_enter() {
    let layout = wm::ArrangementIntention::new(wm::DesktopIntention::Floating(Default::default()));
    let area = R::new(0, 0, 80, 24);
    let initial = R::new(4, 3, 32, 12);
    for finish in [K::Esc, K::Enter] {
        let mut pointer = Pointer::default();
        let mut out = Pending::default();
        for (start, key, resize) in [
            (true, K::Right, false),
            (false, K::Down, true),
            (false, finish, false),
        ] {
            // Every tick starts from the unchanged server projection.
            let mut p = wm::project(
                &layout,
                wm::Size { cols: 80, rows: 24 },
                Default::default(),
                1,
                wm::DEFAULT_MIN_TILE,
            );
            p.tiles = vec![ProjectedTile::Window {
                id: 1,
                rect: initial,
                floating: true,
            }];
            pointer.project(&mut p, area);
            pointer.keyboard_move(
                &mut p,
                PaneId(1),
                start,
                (Some(key), resize),
                (true, &layout.desktop),
                &mut out,
            );
            assert!(out.script.is_none());
            if key == K::Enter {
                assert_eq!(pointer.released, Some((PaneId(1), R::new(5, 3, 32, 13))));
            } else {
                assert!(pointer.released.is_none());
            }
            if key == K::Esc {
                assert_eq!(p.tiles[0].rect(), initial);
            }
        }
        assert!(pointer.moving.is_none());
    }
}

#[test]
fn hud_expires_and_respects_reduced_motion() {
    use vibe_mux::wm::{
        ArrangementIntention, DesktopIntention,
        split::{Preset, SplitNode},
    };
    let layout = ArrangementIntention::new(DesktopIntention::Tiled(
        SplitNode::preset(Preset::Main, &[1, 2, 3, 4]).unwrap(),
    ));
    let mut pointer = Pointer::default();
    let d = Display {
        width: 80,
        height: 24,
        tier: vibe_tui_kit::UiTier::T3,
        lang: UiLang::En,
    };
    let compositor = Compositor::new(d.tier);
    let p = wm::project(
        &layout,
        wm::Size { cols: 80, rows: 24 },
        Default::default(),
        1,
        wm::DEFAULT_MIN_TILE,
    );
    let mut b = Buffer::empty(Rect::new(0, 0, 80, 24));
    pointer.last = Some(wm::Size {
        cols: 120,
        rows: 36,
    });
    pointer.decorate(d, &p, &mut b, &compositor, true);
    assert!(
        b.content
            .iter()
            .map(|c| c.symbol())
            .collect::<String>()
            .contains("120×36 → 80×24")
    );
    pointer.hud.as_mut().unwrap().0 -= std::time::Duration::from_secs(2);
    pointer.decorate(d, &p, &mut b, &compositor, false);
    assert!(pointer.hud.is_none());
}

#[test]
fn border_commits_once_on_release() {
    use wm::{ArrangementIntention, DesktopIntention, split::SplitNode};
    let mut tree = SplitNode::Leaf(1);
    tree.hsplit(1, 2);
    let p = wm::project(
        &ArrangementIntention::new(DesktopIntention::Tiled(tree)),
        wm::Size {
            cols: 120,
            rows: 36,
        },
        Default::default(),
        1,
        wm::DEFAULT_MIN_TILE,
    );
    let d = Display {
        width: 120,
        height: 36,
        tier: vibe_tui_kit::UiTier::T3,
        lang: UiLang::En,
    };
    let mut v = Views::default();
    v.load_config(d);
    v.pointer.area = p.work_area;
    let mut state = ShellState::default();
    let mut out = Pending::default();
    let r = p.tiles[0].rect();
    let x = r.x + r.width - 1;
    v.pointer_event((0, x, 5), &p, &mut state, &mut out, d);
    for dx in [1, 3, 2, 4, 5] {
        v.pointer_event((1, x + dx, 5), &p, &mut state, &mut out, d);
        assert_eq!(v.pointer.border.unwrap().x, x + dx);
        assert!(out.script.is_none());
    }
    v.pointer_event((2, x + 5, 5), &p, &mut state, &mut out, d);
    assert_eq!(out.script.take().as_deref(), Some("resize-pane -t %1 -R 5"));
    v.pointer_event((2, x + 5, 5), &p, &mut state, &mut out, d);
    assert!(out.script.is_none());
}

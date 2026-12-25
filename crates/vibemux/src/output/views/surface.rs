#![deny(unsafe_code)]
use super::*;
use crate::{
    compositor::{Compositor, LayerSurface, WindowSurface, blit_grid_at},
    shell::desktop::{chrome, floating, tile_resize},
};
use vibe_mux::{
    server::Surfaces,
    wm::{ProjectedTile, WindowPlacement},
};
#[allow(clippy::too_many_arguments)]
pub(crate) fn panes(
    d: Display,
    m: &ModelSnapshot,
    w: &Window,
    surfaces: &Surfaces,
    p: &FrameProjection,
    compositor: &Compositor,
    layers: &[LayerSurface],
    snap: Option<(Rect, i32)>,
    scroll_offset: usize,
) -> Buffer {
    paint_panes(
        d,
        m,
        w,
        surfaces,
        p,
        compositor,
        layers,
        snap,
        scroll_offset,
        None,
        None,
    )
}
impl Views {
    pub(crate) fn green_layers(
        &self,
        d: Display,
        m: &ModelSnapshot,
        sid: SessionId,
        wid: WindowId,
        pane: PaneId,
        selected: usize,
    ) -> Vec<LayerSurface> {
        use crate::shell::desktop::green_menu;
        let session = &m.sessions[&sid];
        let window = &m.windows[&wid];
        let mut layers = green_menu::layers(
            d,
            selected,
            green_menu::Target {
                floating: m.panes[&pane].floating,
                title: crate::shell::host::pane_title(m, wid),
                desktop: &window.name,
                number: session
                    .links
                    .iter()
                    .position(|l| l.window == wid)
                    .unwrap_or_default()
                    + 1,
                ..Default::default()
            },
        );
        if let Some(sub) = self.pointer.submenu {
            let names = session
                .links
                .iter()
                .map(|l| m.windows[&l.window].name.as_str())
                .collect::<Vec<_>>();
            let current = session
                .links
                .iter()
                .position(|l| l.window == wid)
                .unwrap_or_default();
            layers.push(green_menu::desktops(d, sub, current, &names));
        }
        layers
    }
    pub fn desktop_key(
        &mut self,
        k: KeyEvent,
        m: &ModelSnapshot,
        window: &Window,
        pane: PaneId,
    ) -> Option<String> {
        let focus = self.pointer.dock_focus.take().filter(|id| {
            window
                .intention
                .minimized
                .iter()
                .any(|entry| entry.id == id.0)
        });
        let script = match k.code {
            K::Enter if focus.is_some() => focus.map(|id| format!("restore-window -t %{}", id.0)),
            K::Enter if m.panes[&pane].exit_code.is_some() => Some(format!("kill-pane -t {pane}")),
            K::Char('r' | 'R' | 'к' | 'К')
                if m.panes[&pane].exit_code.is_some()
                    && !k.modifiers.intersects(
                        crate::input::KeyModifiers::CONTROL | crate::input::KeyModifiers::ALT,
                    ) =>
            {
                Some(format!("respawn-pane -k -t {pane}"))
            }
            _ => None,
        };
        script
    }
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn live_panes(
        &self,
        d: Display,
        m: &ModelSnapshot,
        w: &Window,
        surfaces: &Surfaces,
        p: &FrameProjection,
        compositor: &Compositor,
        layers: &[LayerSurface],
        snap: Option<(Rect, i32)>,
        scroll_offset: usize,
    ) -> Buffer {
        paint_panes(
            d,
            m,
            w,
            surfaces,
            p,
            compositor,
            layers,
            snap,
            scroll_offset,
            self.pointer.hover,
            self.pointer.moving.map(|(id, _)| id),
        )
    }
}
#[allow(clippy::too_many_arguments)]
fn paint_panes(
    d: Display,
    m: &ModelSnapshot,
    w: &Window,
    surfaces: &Surfaces,
    p: &FrameProjection,
    compositor: &Compositor,
    layers: &[LayerSurface],
    snap: Option<(Rect, i32)>,
    scroll_offset: usize,
    hover: Option<(u16, u16)>,
    moving: Option<PaneId>,
) -> Buffer {
    let mut buffers = vec![];
    for t in &p.tiles {
        let (id, floating) = match *t {
            ProjectedTile::Window { id, floating, .. } => (id, floating),
            ProjectedTile::Stack { active, .. } => (active, false),
        };
        let pid = PaneId(id);
        let active = pid == w.active_pane;
        let Some(grid) = surfaces.get(&pid) else {
            continue;
        };
        let pane = &m.panes[&pid];
        let r = t.rect();
        let area = Rect::new(0, 0, r.width, r.height);
        let mut b = Buffer::empty(area);
        let title = if pane.title.is_empty() {
            &w.name
        } else {
            &pane.title
        };
        if matches!(t, ProjectedTile::Stack { .. }) {
            let mut full = Buffer::empty(Rect::new(r.x, r.y, r.width, r.height));
            let mut content = Buffer::empty(area);
            blit_grid_at(
                grid,
                0,
                active && pane.exit_code.is_none(),
                &mut content,
                if active { scroll_offset } else { 0 },
            );
            crate::shell::desktop::resize_ui::paint_stack(
                &mut full,
                t,
                d.tier,
                d.lang,
                |id| &m.panes[&PaneId(id.0)].title,
                &content,
            );
            for y in 0..r.height {
                for x in 0..r.width {
                    b[(x, y)].clone_from(&full[(x + r.x, y + r.y)]);
                }
            }
        } else {
            let margin = if r.width > 4 && r.height > 3 {
                if floating {
                    floating::frame_with_size(
                        &mut b,
                        d.tier,
                        d.lang,
                        title,
                        active,
                        moving == Some(pid),
                    );
                } else {
                    chrome::Chrome {
                        active,
                        icon: chrome::program(title),
                        title,
                        path: &pane.cwd.to_string_lossy(),
                        floating,
                        fixed: pane.fixed_size.is_some(),
                    }
                    .render_with_badge(
                        d.tier,
                        d.lang,
                        area,
                        &mut b,
                        pane.exit_code
                            .filter(|c| *c != 0)
                            .map(|_| ("× 1", vibe_tui_kit::theme::palette::RED)),
                    );
                }
                1
            } else {
                0
            };
            blit_grid_at(
                grid,
                margin,
                active && pane.exit_code.is_none(),
                &mut b,
                if active { scroll_offset } else { 0 },
            );
        }
        if !active
            && hover.is_some_and(|(x, y)| y == r.y && x > r.x && x - r.x <= 7 && x - r.x < r.width)
            && d.tier == vibe_tui_kit::UiTier::T3
        {
            use vibe_tui_kit::theme::palette::*;
            for (x, color) in [(2, RED), (4, AMBER), (6, GREEN)] {
                if let Some(c) = b.cell_mut((x, 0))
                    && c.symbol() == "●"
                {
                    c.fg = color;
                }
            }
        }
        if let Some(code) = pane.exit_code
            && r.width > 2
            && r.height > 2
        {
            chrome::exit_footer(&mut b, d.tier, d.lang, code);
        }
        buffers.push((
            WindowPlacement {
                id,
                rect: r,
                z_order: i32::from(floating),
                floating,
                minimized: false,
            },
            b,
            active,
        ));
    }
    let windows: Vec<_> = buffers
        .iter()
        .map(|(placement, cells, active)| WindowSurface {
            placement: *placement,
            cells,
            active: *active,
            size_owner: true,
            fixed_size: m.panes[&PaneId(placement.id)].fixed_size.is_some(),
        })
        .collect();
    compositor.compose_with_snap(d.width, d.height, &windows, layers, snap)
}

impl Views {
    #[allow(clippy::too_many_arguments)]
    pub fn green(
        &mut self,
        state: &mut crate::shell::host::ShellState,
        m: &ModelSnapshot,
        sid: SessionId,
        wid: WindowId,
        d: Display,
        key: &mut Option<KeyEvent>,
        mouse: &mut Option<(u8, u16, u16)>,
        out: &mut Pending,
        readonly: bool,
    ) -> (Option<wm::floating::SnapZone>, bool, bool) {
        use crate::{input::KeyCode, shell::desktop::green_menu};
        use wm::floating::SnapZone as Z;
        let window = &m.windows[&wid];
        let pane = window.active_pane;
        let session = &m.sessions[&sid];
        let mut placement = None;
        let mut fix = false;
        let mut start_move = false;
        if state.green_menu.is_none() {
            self.pointer.submenu = None;
        }
        if state.green_menu.is_some() {
            use KeyCode::*;
            let mut action_key = key.take().map(|k| k.code);
            if let Some(index) = &mut self.pointer.submenu {
                *mouse = None;
                *index = (*index).min(session.links.len());
                match action_key {
                    Some(Esc | Left) => self.pointer.submenu = None,
                    Some(Down) => *index = (*index + 1).min(session.links.len()),
                    Some(Up) => *index = index.saturating_sub(1),
                    Some(Enter) => {
                        if !readonly {
                            out.script = match session.links.get(*index) {
                                Some(link) if link.window == wid => None,
                                Some(link) => {
                                    Some(format!("join-pane -s {pane} -t {}", link.window))
                                }
                                None => Some("break-pane".into()),
                            };
                        }
                        self.pointer.submenu = None;
                        state.green_menu = None;
                    }
                    _ => (),
                }
                return (None, false, false);
            }
            if let Some((0, x, y)) = mouse.take()
                && self.draft().mouse
                && let Some(i) = green_menu::tile_at(d, x, y)
            {
                state.selected = i;
                action_key = Some(Enter);
            }
            if matches!(action_key, Some(Enter | Right))
                && green_menu::action(state.selected) == Some(green_menu::Action::MoveDesktop)
                && !readonly
            {
                self.pointer.submenu = session.links.iter().position(|l| l.window == wid);
                return (None, false, false);
            }
            match action_key {
                Some(Esc) => state.green_menu = None,
                Some(Down | Right) => {
                    if green_menu::action(state.selected + 1).is_some() {
                        state.selected += 1
                    }
                }
                Some(Up | Left) => state.selected = state.selected.saturating_sub(1),
                Some(Enter) => {
                    use green_menu::Action::*;
                    if let Some(action) = green_menu::action(state.selected) {
                        match action {
                            _ if readonly => self.local.blocked(),
                            Zoom => self.action(A::ZoomPane, out),
                            Full if !m.panes[&pane].floating => self.action(A::ZoomPane, out),
                            Full => placement = Some(Z::Full),
                            Left => placement = Some(Z::Left),
                            Right => placement = Some(Z::Right),
                            Top => placement = Some(Z::Top),
                            Bottom => placement = Some(Z::Bottom),
                            TopLeft => placement = Some(Z::TopLeft),
                            TopRight => placement = Some(Z::TopRight),
                            BottomLeft => placement = Some(Z::BottomLeft),
                            BottomRight => placement = Some(Z::BottomRight),
                            Close => self.action(A::KillPane, out),
                            GridSlot => self.action(A::GridPicker, out),
                            Minimize => self.action(A::Minimize(wid), out),
                            ToggleFloating => self.action(A::ToggleFloating(wid), out),
                            FixedSize => fix = true,
                            MoveKeyboard => start_move = true,
                            OwnDesktop | MoveDesktop => out.script = Some("break-pane".into()),
                        }
                    }
                    state.green_menu = None;
                }
                _ => (),
            }
        }
        (placement, fix, start_move)
    }
}

pub(super) enum MoveUndo {
    Layout(String),
    Swap(PaneId),
    Resize(char, u32),
}

// The server moves a divider, not necessarily the trailing edge of the pane.
// Absolute sizes work on either side and undo even a partially clamped step.
fn tiled_resize(
    desktop: &wm::DesktopIntention,
    area: wm::Rect,
    pane: PaneId,
    key: K,
) -> Option<(char, u32, u32)> {
    let wm::DesktopIntention::Tiled(tree) = desktop else {
        return None;
    };
    let (axis, delta) = match key {
        K::Left => ('x', -4),
        K::Right => ('x', 4),
        K::Up => ('y', -2),
        K::Down => ('y', 2),
        _ => return None,
    };
    let g = tree.geometry(
        wm::split::WideRect {
            x: area.x.into(),
            y: area.y.into(),
            width: area.width.into(),
            height: area.height.into(),
        },
        (1, 1),
    )?;
    let r = g.panes.iter().find(|t| t.0 == pane.0)?.1;
    let (old, full) = if axis == 'x' {
        (r.width, area.width)
    } else {
        (r.height, area.height)
    };
    let new = old.saturating_add_signed(delta).max(1);
    (old < u32::from(full) && old != new).then_some((axis, old, new))
}

impl super::pointer::Pointer {
    // Tiled swaps and resizes apply immediately; floating moves preview until confirmed.
    pub fn keyboard_move(
        &mut self,
        p: &mut FrameProjection,
        pane: PaneId,
        start: bool,
        (key, resize): (Option<K>, bool),
        (floating, desktop): (bool, &wm::DesktopIntention),
        out: &mut Pending,
    ) {
        let area = self.area;
        if start {
            self.initial = None;
        }
        let Some(tile) = p.tiles.iter_mut().find(|t| t.ids().contains(&pane.0)) else {
            self.moving = None;
            return;
        };
        if start {
            self.move_undo.clear();
            self.moving = Some((pane, tile.rect()));
        }
        let Some((id, mut r)) = self.moving.take() else {
            return;
        };
        if pane != id || area.width == 0 || area.height == 0 {
            self.move_undo.clear();
            return;
        }
        if key == Some(K::Esc) {
            if !self.move_undo.is_empty() {
                let mut commands: Vec<_> = self
                    .move_undo
                    .drain(..)
                    .rev()
                    .map(|op| match op {
                        MoveUndo::Layout(script) => script,
                        MoveUndo::Swap(other) => format!("swap-pane -s {pane} -t {other}"),
                        MoveUndo::Resize(axis, old) => {
                            format!("resize-pane -t {pane} -{axis} {old}")
                        }
                    })
                    .collect();
                commands.push(format!("select-pane -t {pane}"));
                out.script = Some(commands.join(" ; "));
            }
            return;
        }
        if !floating {
            let current = tile.rect();
            if key == Some(K::Enter) {
                self.move_undo.clear();
            } else {
                self.moving = Some((pane, current));
                if key == Some(K::Char('=')) {
                    if let wm::DesktopIntention::Tiled(tree) = desktop
                        && let Some((cmd, undo)) = tile_resize::equalize(tree)
                    {
                        self.initial.get_or_insert_with(|| p.clone());
                        self.move_undo.push(MoveUndo::Layout(undo));
                        out.script = Some(cmd);
                    }
                } else if resize {
                    if let Some((axis, old, new)) =
                        key.and_then(|k| tiled_resize(desktop, area, pane, k))
                    {
                        self.initial.get_or_insert_with(|| p.clone());
                        self.move_undo.push(MoveUndo::Resize(axis, old));
                        out.script = Some(format!("resize-pane -t {pane} -{axis} {new}"));
                    }
                } else if let Some(other) = key.and_then(|k| Self::neighbour(p, current, k)) {
                    self.initial = None;
                    self.move_undo.push(MoveUndo::Swap(other));
                    out.script = Some(format!(
                        "swap-pane -s {pane} -t {other} ; select-pane -t {pane}"
                    ));
                }
            }
            return;
        }
        let (dx, dy) = match key {
            Some(K::Left) => (-1, 0),
            Some(K::Right) => (1, 0),
            Some(K::Up) => (0, -1),
            Some(K::Down) => (0, 1),
            _ => (0, 0),
        };
        if resize {
            r.width = r.width.saturating_add_signed(dx).max(10);
            r.height = r.height.saturating_add_signed(dy).max(4);
        } else {
            r.x = r.x.saturating_add_signed(dx);
            r.y = r.y.saturating_add_signed(dy);
        }
        r.width = r.width.min(area.width);
        r.height = r.height.min(area.height);
        r.x = r.x.clamp(area.x, area.x + area.width - r.width);
        r.y = r.y.clamp(area.y, area.y + area.height - r.height);
        if key == Some(K::Enter) {
            self.released = Some((pane, r));
        } else {
            self.moving = Some((pane, r));
        }
        *tile = ProjectedTile::Window {
            id: pane.0,
            rect: r,
            floating: true,
        };
    }
}

impl Views {
    pub(crate) fn gesture(
        &self,
        b: &mut Buffer,
        d: Display,
        m: &ModelSnapshot,
        p: &FrameProjection,
    ) {
        if let Some((id, r)) = self.pointer.moving {
            if m.panes[&id].floating {
                chrome::moving(b, d, r);
            } else {
                tile_resize::draw(b, d, m, id, p, self.pointer.initial.as_ref());
            }
        }
    }
    pub(crate) fn testing_leader(&self) -> bool {
        matches!(self.page, "settings" | "quick")
            && self
                .settings
                .as_ref()
                .is_some_and(|s| s.selected == settings::Setting::Leader)
    }
}

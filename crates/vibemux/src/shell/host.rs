//! A tick owns its entire outbox until every component has returned.
use super::desktop::{green_menu, slim_bar};
use crate::{compositor::LayerSurface, input::InputRoute};
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Arc,
};
use vibe_mux::{
    protocol::{BusCommand, ModelSnapshot, WindowId},
    wm::ExclusiveZones,
};
use vibe_tui_kit::{UiLang, UiTier};

#[derive(Default, Debug, PartialEq, Eq)]
pub struct ShellState {
    pub green_menu: Option<WindowId>,
    pub selected: usize,
}

#[derive(Default, Debug)]
pub struct ShellFrame {
    pub layers: Vec<LayerSurface>,
    pub zones: ExclusiveZones,
    pub commands: Vec<BusCommand>,
}

#[derive(Clone, Copy)]
pub struct Display {
    pub width: u16,
    pub height: u16,
    pub tier: UiTier,
    pub lang: UiLang,
}

pub struct ShellHost {
    state: Option<ShellState>,
    restart_count: u64,
}
impl Default for ShellHost {
    fn default() -> Self {
        Self {
            state: Some(ShellState::default()),
            restart_count: 0,
        }
    }
}
impl ShellHost {
    /// One actor turn. Hold the terminal effects locally until tick succeeds.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn dispatch(
        &mut self,
        model: &Arc<ModelSnapshot>,
        d: Display,
        id: vibe_mux::protocol::ClientId,
        surfaces: &vibe_mux::server::Surfaces,
        router: &mut crate::input::InputRouter,
        views: &mut crate::output::views::Views,
        compositor: &crate::compositor::Compositor,
        bytes: &[u8],
        opening: Option<&str>,
        out: &mut crate::output::in_server_host::Pending,
    ) -> ShellFrame {
        use super::desktop::{dock, resize_ui, ribbon};
        use crate::{
            compositor::CompositorLayer,
            input::{KeyTable, ShellAction as A},
        };
        use ratatui_core::layout::Rect;
        use vibe_tui_kit::widgets::RibbonMode;
        self.tick(model, d, |state, m, f| {
            let client = &m.clients[&id];
            let sid = client.session;
            let session = &m.sessions[&sid];
            let wid = session.active_window.unwrap();
            let window = &m.windows[&wid];
            let rect = Rect::new(0, 0, d.width, d.height);
            let mut key = (!bytes.is_empty()).then(|| crate::output::terminal::decode(bytes));
            views.open(opening);
            if key.is_some_and(|k| {
                k.code == crate::input::KeyCode::Char('b')
                    && k.modifiers.contains(crate::input::KeyModifiers::CONTROL)
            }) {
                views.close();
                state.green_menu = None;
            }
            if let Some(k) = key
                && !views.modal()
                && state.green_menu.is_none()
            {
                key = None;
                match router.key(k, std::time::Instant::now(), id, wid, bytes) {
                    InputRoute::Command(cmd) => f.commands.push(cmd),
                    InputRoute::PaneBytes(b) => out.bytes = b,
                    InputRoute::Shell(A::GreenMenu(w)) => {
                        state.green_menu = Some(w);
                        state.selected = 0;
                    }
                    InputRoute::Shell(a) => views.action(a, out),
                    InputRoute::Consumed => (),
                }
            }
            if state.green_menu.is_some() {
                use crate::input::KeyCode::*;
                match key.take().map(|k| k.code) {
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
                                Zoom | Full => views.action(A::ZoomPane, out),
                                Close => views.action(A::KillPane, out),
                                GridSlot => views.action(A::GridPicker, out),
                                Minimize => views.action(A::Minimize(wid), out),
                                ToggleFloating => views.action(A::ToggleFloating(wid), out),
                                OwnDesktop => out.script = Some("break-pane".into()),
                                _ => (),
                            }
                        }
                        state.green_menu = None;
                    }
                    _ => (),
                }
            }
            let bar = slim_bar::render(
                d,
                m,
                slim_bar::Context {
                    session: sid,
                    client: id,
                    time: "",
                },
            );
            f.zones = bar.exclusive_zone;
            f.layers.push(bar);
            if let Some(r) = ribbon::ribbon(
                rect,
                d.tier,
                d.lang,
                RibbonMode::AutoHide,
                router.table() == KeyTable::Prefix,
                views.tab,
            ) {
                f.layers.push(r.surface);
            }
            let intention = views.intention(window);
            if let Some(v) = dock::dock(
                rect,
                d.tier,
                d.lang,
                &intention,
                dock::DockVisibility::Always,
                false,
                |p| dock::DockItem {
                    icon: "□",
                    title: &m.panes[&vibe_mux::protocol::PaneId(p.0)].title,
                    activity: false,
                },
            ) {
                f.zones.bottom = v.surface.exclusive_zone.bottom;
                f.layers.push(v.surface);
            }
            let projection = vibe_mux::wm::project(
                &intention,
                vibe_mux::wm::Size {
                    cols: d.width,
                    rows: d.height,
                },
                f.zones,
                window.active_pane.0,
                vibe_mux::wm::DEFAULT_MIN_TILE,
            );
            for tile in &projection.tiles {
                f.layers
                    .extend(resize_ui::stack_strip(tile, d.tier, d.lang, |p| {
                        &m.panes[&vibe_mux::protocol::PaneId(p.0)].title
                    }));
                f.layers
                    .extend(resize_ui::stack_footer(tile, d.tier, d.lang));
            }
            if projection.summary.tiny_hidden_count > 0 {
                f.layers.push(resize_ui::tiny_strip(
                    rect,
                    d.tier,
                    d.lang,
                    &window.name,
                    projection.summary.tiny_hidden_count,
                ));
            }
            if state.green_menu.is_some() {
                f.layers.extend(green_menu::layers(
                    d,
                    state.selected,
                    green_menu::Target {
                        title: &window.name,
                        desktop: &session.name,
                        ..Default::default()
                    },
                ));
            }
            let mut scene = crate::output::views::panes(
                d,
                m,
                window,
                surfaces,
                &projection,
                compositor,
                &f.layers,
            );
            views.paint(d, m, sid, &mut scene, key, out, &projection);
            out.refresh = out.script.is_some();
            f.layers = vec![LayerSurface {
                id: 0,
                rect,
                cells: scene,
                layer: CompositorLayer::Overlay,
                exclusive_zone: f.zones,
                opacity_dim: false,
            }];
        })
    }

    pub fn restart_count(&self) -> u64 {
        self.restart_count
    }

    /// Use the same unwind boundary for event handling and painting. No effect
    /// escapes through a sender or a callback while a frame is being built.
    pub fn tick(
        &mut self,
        snapshot: &Arc<ModelSnapshot>,
        display: Display,
        render: impl FnOnce(&mut ShellState, &ModelSnapshot, &mut ShellFrame),
    ) -> ShellFrame {
        let snapshot = Arc::clone(snapshot);
        let mut state = self.state.take().unwrap_or_default();
        match catch_unwind(AssertUnwindSafe(|| {
            let mut frame = ShellFrame::default();
            render(&mut state, &snapshot, &mut frame);
            frame
        })) {
            Ok(frame) => {
                self.state = Some(state);
                frame
            }
            Err(_) => {
                drop(state);
                self.state = Some(ShellState::default());
                self.restart_count = self.restart_count.saturating_add(1);
                let layer = slim_bar::notice(
                    display,
                    display
                        .lang
                        .tr("Shell restarted · Ctrl+B", "Оболочка перезапущена · Ctrl+B"),
                );
                ShellFrame {
                    zones: layer.exclusive_zone,
                    layers: vec![layer],
                    commands: Vec::new(),
                }
            }
        }
    }

    /// Submit only shell routes and bus commands; pane bytes belong to input.
    pub fn desktop(
        &mut self,
        snapshot: &Arc<ModelSnapshot>,
        display: Display,
        context: slim_bar::Context<'_>,
        events: impl IntoIterator<Item = InputRoute>,
    ) -> ShellFrame {
        self.desktop_with_target(snapshot, display, context, events, None, None)
    }
    pub fn desktop_with_target(
        &mut self,
        snapshot: &Arc<ModelSnapshot>,
        display: Display,
        context: slim_bar::Context<'_>,
        events: impl IntoIterator<Item = InputRoute>,
        target: Option<green_menu::Target<'_>>,
        mode: Option<slim_bar::Mode>,
    ) -> ShellFrame {
        self.tick(snapshot, display, |state, model, frame| {
            for event in events {
                match event {
                    InputRoute::Command(command) => frame.commands.push(command),
                    InputRoute::Shell(crate::input::ShellAction::GreenMenu(id)) => {
                        state.green_menu = (state.green_menu != Some(id)).then_some(id);
                        state.selected = 0;
                    }
                    _ => {}
                }
            }
            let session = model.sessions.get(&context.session);
            let bar = slim_bar::render_with_mode(display, model, context, mode);
            frame.zones = bar.exclusive_zone;
            frame.layers.push(bar);
            if let Some(id) = state.green_menu {
                let target = target.unwrap_or_else(|| {
                    let name = |id| model.windows.get(&id).map_or("", |w| w.name.as_str());
                    let active = session.and_then(|s| s.active_window).unwrap_or(id);
                    let number = session
                        .and_then(|s| s.links.iter().position(|v| v.window == active))
                        .unwrap_or(0)
                        + 1;
                    green_menu::Target {
                        title: name(id),
                        desktop: name(active),
                        number,
                        ..Default::default()
                    }
                });
                frame
                    .layers
                    .extend(green_menu::layers(display, state.selected, target));
            }
        })
    }
}
impl ShellFrame {
    pub fn compose(
        &self,
        d: Display,
        windows: &[crate::compositor::WindowSurface<'_>],
    ) -> ratatui_core::buffer::Buffer {
        use crate::compositor::{Compositor, CompositorLayer, WindowSurface};
        use vibe_mux::wm::{Rect, WindowPlacement};
        use vibe_tui_kit::theme::{mix_color, palette::*};
        // Pre-shade decorated snapshots: the generic compositor otherwise
        // dims the title, badges and empty panel along with terminal text.
        let shaded: Vec<_> = windows
            .iter()
            .map(|w| {
                if w.active || d.tier != UiTier::T3 || w.placement.minimized {
                    return None;
                }
                let mut cells = w.cells.clone();
                let a = cells.area;
                if a.width < 3 || a.height < 3 || cells[(a.x, a.y)].symbol() != "╭" {
                    return None;
                }
                for y in a.y + 1..a.bottom() - 1 {
                    let left = a.x + 1;
                    let end = (left..a.right() - 1)
                        .rev()
                        .find(|&x| cells[(x, y)].symbol() != " ")
                        .map_or(left, |x| x + 1);
                    for x in left + 1..end {
                        let cell = &mut cells[(x, y)];
                        // The canvas rounds exact half channels to even. For these
                        // two panel inks the blue half must round down, not up.
                        let background = if cell.bg == PANEL && matches!(cell.fg, TXT | GREEN) {
                            // Lower just the panel blue channel by one before mixing.
                            mix_color(PANEL, BG, 0.075)
                        } else {
                            cell.bg
                        };
                        cell.fg = mix_color(cell.fg, background, 0.25);
                    }
                }
                Some(cells)
            })
            .collect();
        let mut surfaces: Vec<_> = windows
            .iter()
            .zip(&shaded)
            .map(|(&w, cells)| match cells {
                Some(cells) => WindowSurface {
                    cells,
                    active: true,
                    ..w
                },
                None => w,
            })
            .collect();
        // Use the compositor’s floating shadow mask for both menu cards.
        // Keep the original overlays above top surfaces and other chrome.
        for layer in self
            .layers
            .iter()
            .filter(|l| l.layer == CompositorLayer::Overlay && matches!(l.id, 15 | 16))
        {
            let r = layer.rect;
            surfaces.push(WindowSurface {
                placement: WindowPlacement {
                    id: layer.id,
                    rect: Rect::new(r.x, r.y, r.width, r.height),
                    floating: true,
                    minimized: false,
                    z_order: windows
                        .iter()
                        .map(|w| w.placement.z_order)
                        .max()
                        .unwrap_or_default(),
                },
                cells: &layer.cells,
                active: true,
                size_owner: true,
                fixed_size: false,
            });
        }
        Compositor::new(d.tier).compose(d.width, d.height, &surfaces, &self.layers)
    }
}

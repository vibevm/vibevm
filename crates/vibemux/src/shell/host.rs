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
pub(crate) fn pane_title(model: &ModelSnapshot, id: WindowId) -> &str {
    let Some(w) = model.windows.get(&id) else {
        return "";
    };
    model
        .panes
        .get(&w.active_pane)
        .map(|p| p.title.as_str())
        .filter(|t| !t.is_empty())
        .unwrap_or(&w.name)
}
impl ShellHost {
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
                        title: pane_title(model, id),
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

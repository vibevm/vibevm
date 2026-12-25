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
            let bar = slim_bar::render(display, model, context);
            frame.zones = bar.exclusive_zone;
            frame.layers.push(bar);
            if state.green_menu.is_some() {
                frame
                    .layers
                    .push(green_menu::render(display, state.selected));
            }
        })
    }
}

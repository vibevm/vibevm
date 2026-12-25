pub mod commands;
pub mod formats;
pub mod parser;
pub mod target;

use crate::{
    model::{DesktopSizePolicy, MuxState},
    panes::Action,
    protocol::{BusCommand, CommandResult, Size},
    wm::{FloatingEntry, Rect, floating::FloatingPolicy},
};
use std::time::Instant;

pub trait CommandBus {
    fn dispatch(&mut self, command: BusCommand, now: Instant) -> CommandResult;
}
impl CommandBus for MuxState {
    fn dispatch(&mut self, command: BusCommand, now: Instant) -> CommandResult {
        match command {
            BusCommand::Snapshot => return CommandResult::Snapshot(self.snapshot()),
            BusCommand::RefreshClient { client, window } => {
                let Some(source) = self.clients.get(&client) else {
                    return CommandResult::Error("unknown client".into());
                };
                if !self
                    .sessions
                    .get(&source.session)
                    .is_some_and(|s| s.links.iter().any(|link| link.window == window))
                {
                    return CommandResult::Error("window not linked".into());
                }
                let Some(target) = self.windows.get_mut(&window) else {
                    return CommandResult::Error("unknown window".into());
                };
                target.update_size(client, &source.capabilities, Action::Take, now);
            }
            BusCommand::ToggleFixedSize { window, pane, size } => {
                let Some(p) = self
                    .panes
                    .get_mut(&pane)
                    .filter(|p| p.window == window && self.windows.contains_key(&window))
                else {
                    return CommandResult::Error("unknown pane".into());
                };
                p.fixed_size = p.fixed_size.is_none().then_some(size);
            }
            BusCommand::PlaceFloating {
                window,
                pane,
                anchor,
            } => {
                let Some(target) = self.windows.get_mut(&window) else {
                    return CommandResult::Error("unknown window".into());
                };
                if !self
                    .panes
                    .get(&pane)
                    .is_some_and(|p| p.window == window && !p.minimized)
                {
                    return CommandResult::Error("unknown pane".into());
                }
                target.intention.zoomed = None;
                target.intention.floating_overlay = Some(FloatingEntry { id: pane.0, anchor });
                self.sync_floating();
            }
            BusCommand::ToggleFloating { window, pane }
            | BusCommand::MinimizePane { window, pane } => {
                let Some(target) = self.windows.get_mut(&window) else {
                    return CommandResult::Error("unknown window".into());
                };
                let Some(p) = self.panes.get_mut(&pane).filter(|p| p.window == window) else {
                    return CommandResult::Error("unknown pane".into());
                };
                if matches!(command, BusCommand::MinimizePane { .. }) {
                    if target.intention.minimize(pane.0) {
                        p.minimized = true;
                    }
                } else {
                    let Size { cols, rows } = target.sizing().size();
                    let overlay = &mut target.intention.floating_overlay;
                    *overlay = (!overlay.is_some_and(|e| e.id == pane.0)).then(|| FloatingEntry {
                        id: pane.0,
                        anchor: FloatingPolicy::initial(Rect::new(0, 0, cols, rows)),
                    });
                    self.sync_floating();
                }
            }
            BusCommand::RestoreLastMinimized { window } => {
                let Some(target) = self.windows.get_mut(&window) else {
                    return CommandResult::Error("unknown window".into());
                };
                if let Some(entry) = target.intention.minimized.pop() {
                    let pane = crate::protocol::PaneId(entry.id);
                    if let Some(p) = self.panes.get_mut(&pane).filter(|p| p.window == window) {
                        p.minimized = false;
                        target.active_pane = pane;
                    }
                }
            }
            BusCommand::ResizeWindow { window, size } => {
                if size.cols == 0 || size.rows == 0 {
                    return CommandResult::Error("invalid size".into());
                }
                let Some(target) = self.windows.get_mut(&window) else {
                    return CommandResult::Error("unknown window".into());
                };
                target.set_policy(DesktopSizePolicy::Manual(size.cols, size.rows));
            }
        }
        CommandResult::Ok
    }
}

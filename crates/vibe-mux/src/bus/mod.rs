pub mod commands;
pub mod formats;
pub mod parser;
pub mod target;

use crate::{
    model::{DesktopSizePolicy, MuxState},
    panes::Action,
    protocol::{BusCommand, CommandResult, Size},
    wm::{FloatingEntry, Rect, floating::FloatingAnchor},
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
                        anchor: FloatingAnchor::nearest(
                            Rect::new(cols / 8, rows / 8, cols / 2, rows / 2),
                            Rect::new(0, 0, cols, rows),
                        ),
                    });
                    for (id, pane) in self.panes.iter_mut().filter(|(_, p)| p.window == window) {
                        pane.floating = overlay.is_some_and(|entry| entry.id == id.0);
                    }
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

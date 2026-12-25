pub mod commands;
pub mod formats;
pub mod parser;
pub mod target;

use crate::{
    model::{DesktopSizePolicy, MuxState},
    panes::Action,
    protocol::{BusCommand, CommandResult},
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

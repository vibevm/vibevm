use super::Pane;
use crate::protocol::{PaneId, Size, WindowId};
use std::{
    collections::{BTreeMap, BTreeSet},
    time::{Duration, Instant},
};

const QUIET: Duration = Duration::from_millis(100);
const MAX_WAIT: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PtyResize {
    pub pane: PaneId,
    pub size: Size,
}
struct Pending {
    size: Size,
    changed: Instant,
    deadline: Instant,
}
#[derive(Default)]
pub struct ResizeScheduler {
    pending: BTreeMap<PaneId, Pending>,
    sent: BTreeMap<PaneId, (Size, Instant)>,
    hidden: BTreeSet<WindowId>,
    revealed: BTreeSet<WindowId>,
}
impl ResizeScheduler {
    pub fn set_visible(&mut self, window: WindowId, visible: bool) {
        if visible {
            if self.hidden.remove(&window) {
                self.revealed.insert(window);
            }
        } else {
            self.hidden.insert(window);
        }
    }
    pub(crate) fn just_revealed(&self, window: WindowId) -> bool {
        self.revealed.contains(&window)
    }
    pub(crate) fn forget_window(&mut self, window: WindowId) {
        self.hidden.remove(&window);
        self.revealed.remove(&window);
    }
    pub fn forget(&mut self, id: PaneId) {
        self.pending.remove(&id);
        self.sent.remove(&id);
    }
    pub fn queue(&mut self, id: PaneId, size: Size, now: Instant) {
        if size.cols == 0 || size.rows == 0 || self.sent.get(&id).is_some_and(|s| s.0 == size) {
            self.pending.remove(&id);
            return;
        }
        // Anchor consecutive drag deadlines to emission, not the next input tick.
        let deadline = self
            .sent
            .get(&id)
            .filter(|(_, last)| now.saturating_duration_since(*last) < QUIET)
            .map_or(now, |s| s.1)
            + MAX_WAIT;
        let pending = self.pending.entry(id).or_insert(Pending {
            size,
            changed: now,
            deadline,
        });
        if pending.size != size {
            pending.size = size;
            pending.changed = now;
        }
    }
    pub fn poll(&mut self, panes: &BTreeMap<PaneId, Pane>, now: Instant) -> Vec<PtyResize> {
        self.drain_sync(panes, now, false)
    }
    /// CLI commands bypass pacing, but cannot override pane locks or visibility.
    pub fn flush_sync(&mut self, panes: &BTreeMap<PaneId, Pane>, now: Instant) -> Vec<PtyResize> {
        self.drain_sync(panes, now, true)
    }
    fn drain_sync(
        &mut self,
        panes: &BTreeMap<PaneId, Pane>,
        now: Instant,
        sync: bool,
    ) -> Vec<PtyResize> {
        let mut commands = Vec::new();
        self.pending.retain(|&id, p| {
            let Some(pane) = panes.get(&id) else {
                return false;
            };
            if pane.fixed_size.is_some() {
                self.sent.remove(&id);
                return false;
            }
            if self.hidden.contains(&pane.window)
                || (!sync
                    && !self.revealed.contains(&pane.window)
                    && now < p.deadline
                    && now.saturating_duration_since(p.changed) < QUIET)
            {
                return true;
            }
            self.sent.insert(id, (p.size, now));
            commands.push(PtyResize {
                pane: id,
                size: p.size,
            });
            false
        });
        self.revealed.clear();
        commands
    }
}

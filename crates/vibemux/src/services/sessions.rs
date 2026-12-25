use std::collections::{BTreeMap, VecDeque};
use vibe_mux::protocol::{PaneId, SessionId, Size};

#[derive(Clone, Debug)]
pub struct Exit {
    pub pane: PaneId,
    pub code: Option<i32>,
}
#[derive(Default)]
struct History {
    count: u64,
    detached: Option<(u64, Size)>,
    recent_exits: VecDeque<Exit>,
}
#[derive(Default)]
pub struct Sessions(BTreeMap<SessionId, History>);
pub const MAX_EXITS: usize = 32;
#[derive(Debug)]
pub struct WelcomeBack {
    pub total_exits: u64,
    pub recent_exits: Vec<Exit>,
    pub resize_adapted: bool,
}
impl WelcomeBack {
    pub fn summary(&self) -> String {
        let mut text = format!("While away: {} pane exits", self.total_exits);
        if self.resize_adapted {
            text.push_str(". Layout adapted to the new terminal size");
        }
        text
    }
}
impl Sessions {
    pub fn detach(&mut self, id: SessionId, size: Size) {
        let h = self.0.entry(id).or_default();
        h.detached.get_or_insert((h.count, size));
    }
    pub fn exited(&mut self, id: SessionId, exit: Exit) {
        let h = self.0.entry(id).or_default();
        h.count += 1;
        if h.recent_exits.len() == MAX_EXITS {
            h.recent_exits.pop_front();
        }
        h.recent_exits.push_back(exit);
    }
    pub fn attach(&mut self, id: SessionId, size: Size) -> Option<WelcomeBack> {
        let h = self.0.get_mut(&id)?;
        let (mark, old) = h.detached.take()?;
        let total_exits = h.count - mark;
        let keep = total_exits.min(MAX_EXITS as u64) as usize;
        Some(WelcomeBack {
            total_exits,
            recent_exits: h
                .recent_exits
                .range(h.recent_exits.len() - keep..)
                .cloned()
                .collect(),
            resize_adapted: old != size,
        })
    }
    pub fn forget(&mut self, id: SessionId) {
        self.0.remove(&id);
    }
}

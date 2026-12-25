use super::options::WindowSize;
use crate::{
    panes::Action,
    protocol::{ClientCapabilities, ClientId, Size},
};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesktopSizePolicy {
    Latest,
    Largest,
    Smallest,
    Manual(u16, u16),
}
impl DesktopSizePolicy {
    pub fn from_option(option: WindowSize, current: Size) -> Self {
        match option {
            WindowSize::Latest => Self::Latest,
            WindowSize::Largest => Self::Largest,
            WindowSize::Smallest => Self::Smallest,
            WindowSize::Manual => Self::Manual(current.cols, current.rows),
        }
    }
}
#[derive(Clone, Debug)]
pub struct DesktopSizing {
    policy: DesktopSizePolicy,
    size: Size,
    owner: Option<(ClientId, Instant)>,
    eligible: BTreeMap<ClientId, Size>,
}
impl DesktopSizing {
    pub fn new(size: Size) -> Self {
        Self {
            policy: DesktopSizePolicy::Latest,
            size,
            owner: None,
            eligible: BTreeMap::new(),
        }
    }
    pub fn size(&self) -> Size {
        self.size
    }
    pub fn owner(&self) -> Option<ClientId> {
        self.owner.map(|o| o.0)
    }
    pub fn policy(&self) -> DesktopSizePolicy {
        self.policy
    }
    pub(super) fn set_policy(&mut self, policy: DesktopSizePolicy) -> Option<Size> {
        if self.policy == policy {
            return None;
        }
        self.policy = policy;
        self.owner = None;
        self.resolve()
    }
    pub fn detach(&mut self, id: ClientId) -> Option<Size> {
        self.eligible.remove(&id);
        if self.owner() == Some(id) {
            self.owner = None;
        }
        self.resolve()
    }
    pub fn update(
        &mut self,
        id: ClientId,
        client: &ClientCapabilities,
        action: Action,
        now: Instant,
    ) -> Option<Size> {
        let size = Size {
            cols: client.size.cols,
            rows: client.size.rows,
        };
        if client.read_only || client.ignore_size || size.cols == 0 || size.rows == 0 {
            return self.detach(id);
        }
        self.eligible.insert(id, size);
        // Layout notifications update dimensions but do not reset the input idle timer.
        if self.policy == DesktopSizePolicy::Latest
            && action != Action::Layout
            && (action == Action::Take
                || self.owner.is_none_or(|(owner, last)| {
                    owner == id || now.saturating_duration_since(last) >= Duration::from_secs(2)
                }))
        {
            self.owner = Some((id, now));
        }
        self.resolve()
    }
    fn resolve(&mut self) -> Option<Size> {
        use DesktopSizePolicy::*;
        let next = match self.policy {
            Manual(cols, rows) => Size { cols, rows },
            Latest => *self.eligible.get(&self.owner()?)?,
            Largest | Smallest => {
                let largest = self.policy == Largest;
                let choose = |a: u16, b: u16| if largest { a.max(b) } else { a.min(b) };
                self.eligible.values().copied().reduce(|a, b| Size {
                    cols: choose(a.cols, b.cols),
                    rows: choose(a.rows, b.rows),
                })?
            }
        };
        (std::mem::replace(&mut self.size, next) != next).then_some(next)
    }
}

use std::collections::BTreeMap;
use vibe_mux::protocol::{SessionId, WindowId};

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Alerts {
    pub bells: u64,
    pub activity: bool,
}
#[derive(Default)]
pub struct Notifications(BTreeMap<(SessionId, WindowId), Alerts>);
impl Notifications {
    pub(crate) fn retain(&mut self, mut keep: impl FnMut(SessionId, WindowId) -> bool) {
        self.0.retain(|&(s, w), _| keep(s, w));
    }
    pub fn bell(&mut self, desktop: SessionId, window: WindowId) {
        let alerts = self.0.entry((desktop, window)).or_default();
        alerts.bells = alerts.bells.saturating_add(1);
    }
    pub fn activity(&mut self, desktop: SessionId, window: WindowId) {
        self.0.entry((desktop, window)).or_default().activity = true;
    }
    pub fn pending(&self, desktop: SessionId, window: WindowId) -> Alerts {
        self.0.get(&(desktop, window)).copied().unwrap_or_default()
    }
    pub fn acknowledge(&mut self, desktop: SessionId, window: WindowId) -> Alerts {
        self.0.remove(&(desktop, window)).unwrap_or_default()
    }
}

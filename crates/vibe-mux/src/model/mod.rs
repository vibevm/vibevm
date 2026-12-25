pub mod options;
pub mod scheduler;
pub mod sizing;
use crate::{
    protocol::*,
    wm::{ArrangementIntention, ArrangementMemory},
};
pub use options::OptionStore;
pub use sizing::{DesktopSizePolicy, DesktopSizing};
use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

#[derive(Clone, Debug)]
pub struct WindowLink {
    pub index: u32,
    pub window: WindowId,
}
#[derive(Clone, Debug)]
pub struct Session {
    pub name: String,
    pub links: Vec<WindowLink>,
    pub active_window: Option<WindowId>,
    pub options: OptionStore,
}
#[derive(Clone, Debug)]
pub struct Window {
    pub name: String,
    pub intention: ArrangementIntention,
    pub memory: ArrangementMemory,
    pub active_pane: PaneId,
    sizing: DesktopSizing,
}
impl Window {
    pub fn new(
        name: String,
        intention: ArrangementIntention,
        active_pane: PaneId,
        options: &OptionStore,
    ) -> Self {
        let mut window = Self {
            name,
            intention,
            active_pane,
            memory: ArrangementMemory::default(),
            sizing: DesktopSizing::new(options.default_size),
        };
        window.set_policy(DesktopSizePolicy::from_option(
            options.window_size,
            options.default_size,
        ));
        window
    }
    pub fn sizing(&self) -> &DesktopSizing {
        &self.sizing
    }
    pub fn set_policy(&mut self, policy: DesktopSizePolicy) -> Option<Size> {
        self.memory.manual_size_lock = matches!(policy, DesktopSizePolicy::Manual(..));
        self.sizing.set_policy(policy)
    }
    pub fn update_size(
        &mut self,
        id: ClientId,
        caps: &ClientCapabilities,
        action: crate::panes::Action,
        now: std::time::Instant,
    ) -> Option<Size> {
        self.sizing.update(id, caps, action, now)
    }
}
#[derive(Clone, Debug)]
pub struct Pane {
    pub window: WindowId,
    pub fixed_size: Option<Size>,
    pub minimized: bool,
    pub floating: bool,
    pub title: String,
    pub cwd: PathBuf,
    pub pid: Option<u32>,
    pub activity: bool,
    pub bell: bool,
}
impl Pane {
    pub fn new(window: WindowId) -> Self {
        Self {
            window,
            fixed_size: None,
            minimized: false,
            floating: false,
            title: String::new(),
            cwd: PathBuf::new(),
            pid: None,
            activity: false,
            bell: false,
        }
    }
}
#[derive(Clone, Debug)]
pub struct Client {
    pub copy_mode_req: Option<(PaneId, bool)>,
    pub session: SessionId,
    pub capabilities: ClientCapabilities,
}

#[derive(Default)]
pub struct MuxState {
    pub marked_pane: Option<(SessionId, WindowId, PaneId)>,
    pub sessions: BTreeMap<SessionId, Session>,
    pub windows: BTreeMap<WindowId, Window>,
    pub panes: BTreeMap<PaneId, Pane>,
    pub clients: BTreeMap<ClientId, Client>,
    pub paste_buffers: BTreeMap<String, Vec<u8>>,
    pub options: OptionStore,
    pub scheduler: scheduler::ResizeScheduler,
}
impl MuxState {
    pub fn create_session(&mut self, id: SessionId, name: String, ui: bool) -> bool {
        let std::collections::btree_map::Entry::Vacant(slot) = self.sessions.entry(id) else {
            return false;
        };
        slot.insert(Session {
            name,
            links: vec![],
            active_window: None,
            options: self.options.session(ui),
        });
        true
    }
    pub fn attach(
        &mut self,
        id: ClientId,
        session: SessionId,
        capabilities: ClientCapabilities,
    ) -> bool {
        if !self.sessions.contains_key(&session) {
            return false;
        }
        self.detach(id);
        if capabilities.is_ui_client && !capabilities.read_only {
            if let Some(target) = self.sessions.get_mut(&session) {
                target.options.attach_ui();
            }
        }
        self.clients.insert(
            id,
            Client {
                copy_mode_req: None,
                session,
                capabilities,
            },
        );
        true
    }
    pub fn detach(&mut self, id: ClientId) {
        if self.clients.remove(&id).is_some() {
            for window in self.windows.values_mut() {
                window.sizing.detach(id);
            }
        }
    }
    pub fn snapshot(&self) -> Arc<ModelSnapshot> {
        Arc::new(ModelSnapshot {
            sessions: self.sessions.clone(),
            windows: self.windows.clone(),
            panes: self.panes.clone(),
            clients: self.clients.clone(),
            options: self.options.clone(),
            paste_buffers: self.paste_buffers.clone(),
        })
    }
}

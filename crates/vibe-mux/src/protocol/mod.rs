//! In-process contract shared by command producers and the server.
use crate::model::{Client, Pane, Session, Window, options::OptionStore};
pub use crate::{term::TermSize, wm::Size};
use std::{collections::BTreeMap, fmt, sync::Arc};

macro_rules! id {
    ($name:ident, $prefix:literal) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
        pub struct $name(pub u64);
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}{}", $prefix, self.0)
            }
        }
    };
}
id!(SessionId, "$");
id!(WindowId, "@");
id!(PaneId, "%");
id!(ClientId, "client-");

#[derive(Clone, Debug)]
pub struct ClientCapabilities {
    pub size: TermSize,
    pub tier_t3: bool,
    pub read_only: bool,
    pub ignore_size: bool,
    pub is_ui_client: bool,
    pub label: String,
}

#[derive(Clone, Debug)]
pub enum BusCommand {
    Snapshot,
    ToggleFloating {
        window: WindowId,
        pane: PaneId,
    },
    MinimizePane {
        window: WindowId,
        pane: PaneId,
    },
    RestoreLastMinimized {
        window: WindowId,
    },
    RefreshClient {
        client: ClientId,
        window: WindowId,
    },
    ToggleFixedSize {
        window: WindowId,
        pane: PaneId,
        size: Size,
    },
    TilePlacement {
        window: WindowId,
        pane: PaneId,
        zone: crate::wm::floating::SnapZone,
    },
    PlaceFloating {
        window: WindowId,
        pane: PaneId,
        anchor: crate::wm::floating::FloatingAnchor,
    },
    ResizeWindow {
        window: WindowId,
        size: Size,
    },
}
#[derive(Clone, Debug)]
pub enum CommandResult {
    Ok,
    Snapshot(Arc<ModelSnapshot>),
    Error(String),
}
#[derive(Clone, Debug)]
pub enum ServerEvent {
    Changed(Arc<ModelSnapshot>),
    Bell(PaneId),
    Activity(PaneId),
}

/// Detached from live state; never carries PTY handles or queued effects.
#[derive(Clone, Debug)]
pub struct ModelSnapshot {
    pub sessions: BTreeMap<SessionId, Session>,
    pub windows: BTreeMap<WindowId, Window>,
    pub panes: BTreeMap<PaneId, Pane>,
    pub clients: BTreeMap<ClientId, Client>,
    pub options: OptionStore,
    pub paste_buffers: BTreeMap<String, Vec<u8>>,
}

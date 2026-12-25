//! Layer 6: translate events into ordered effects without touching live state.
mod keys;
mod mouse;
pub use keys::*;
pub use mouse::*;
use vibe_mux::protocol::{BusCommand, PaneId, WindowId};

#[derive(Debug)]
pub enum InputRoute {
    Shell(ShellAction),
    Command(BusCommand),
    PaneBytes(Vec<u8>),
    Consumed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

/// Shell intents include operations not yet represented by the server bus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellAction {
    PreviousDesktop,
    NextDesktop,
    SelectDesktop(u8),
    MissionControl,
    Expose,
    Switcher,
    SearchEverywhere,
    Focus(Direction),
    NextPane,
    LastPane,
    Move(Direction),
    MoveToDesktop(u8),
    GridPicker,
    GridSlot(char),
    Minimize(WindowId),
    RestoreLastMinimized,
    GreenMenu(WindowId),
    ToggleFloating(WindowId),
    Detach,
    Sessions,
    SplitVertical,
    SplitHorizontal,
    NewWindow,
    KillPane,
    ZoomPane,
    RenameWindow,
    EnterScroll,
    CloseWindow(WindowId),
    CommandPrompt,
    Help,
    DisplayPanes,
    SwapPreviousPane,
    SwapNextPane,
    RibbonTab(char),
    RibbonActionTab(WindowId),
    RibbonAction(&'static str),
    OverlayClick {
        layer: u64,
        x: u16,
        y: u16,
    },
    DockItem(WindowId),
    FocusPane(PaneId),
    ResizeBorder {
        first: PaneId,
        second: PaneId,
        dx: i32,
        dy: i32,
    },
    MoveFloating {
        window: WindowId,
        x: u16,
        y: u16,
    },
    Snap(WindowId, vibe_mux::wm::floating::SnapZone),
}

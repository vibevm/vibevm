#![deny(unsafe_code)]

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct EditorPosition {
    pub(crate) line: usize,
    pub(crate) col: usize,
    pub(crate) scroll_top: usize,
    pub(crate) view_mode: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum EditorCommand {
    MoveLeft,
    MoveRight,
    MoveUp,
    MoveDown,
    MoveWordLeft,
    MoveWordRight,
    MoveLineStart,
    MoveLineEnd,
    MoveDocStart,
    MoveDocEnd,
    PageUp,
    PageDown,

    SelectLeft,
    SelectRight,
    SelectUp,
    SelectDown,
    SelectLineStart,
    SelectLineEnd,
    SelectAll,

    InsertChar(char),
    InsertNewline,
    InsertTab,
    Backspace,
    Delete,
    DeleteLine,
    DuplicateLine,
    MoveLineUp,
    MoveLineDown,
    Undo,
    Redo,

    Copy,
    Cut,
    Paste,

    Save,
    Find,
    Replace,
    GotoLine,
    LastEditLocation,
    ToggleWrap,
    ToggleMinimap,
    ToggleSpecialChars,
    CycleRevealPolicy,
    Close,
}

#![deny(unsafe_code)]
use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CursorState {
    Active,
    Inactive,
    None,
}
/// Returns the writable part, excluding the monochrome marker.
pub(crate) fn paint_row_bg(row: Rect, state: CursorState, theme: &Theme, buf: &mut Buffer) -> Rect {
    let mut row = row.intersection(buf.area);
    let s = SystemStyle(theme);
    let style = match state {
        CursorState::Active => s.active(),
        CursorState::Inactive => s.inactive(),
        CursorState::None => return row,
    };
    fill(row, style, buf);
    if state == CursorState::Active && s.mono() && !row.is_empty() {
        buf[(row.x, row.y)].set_symbol(">");
        row.x += 1;
        row.width -= 1;
    }
    row
}

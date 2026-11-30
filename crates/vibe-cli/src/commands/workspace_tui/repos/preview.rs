//! Wave G extension point: do not read image files or remote documents during form rendering.
use super::data::PackageRow;
use ratatui_core::layout::Rect;
pub(super) enum Source<'a> {
    Local(&'a str),
    Package(&'a PackageRow),
}
pub(super) fn body(area: Rect, source: Option<Source<'_>>) -> Rect {
    match source {
        Some(Source::Local(_path)) => area,
        Some(Source::Package(_row)) => area,
        None => area,
    }
}

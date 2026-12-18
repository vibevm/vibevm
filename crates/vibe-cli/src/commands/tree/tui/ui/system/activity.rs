#![deny(unsafe_code)]
use super::{screen_frame::StatusKind, *};
pub(crate) fn paint_loading(inner: Rect, message: &str, theme: &Theme, buf: &mut Buffer) {
    empty::EmptyState::paint(inner, message, None, theme, buf)
}
pub(crate) struct BackgroundActivity<'a> {
    pub verb: &'a str,
    pub target: &'a str,
    pub detail: &'a str,
    pub kind: StatusKind,
}
impl BackgroundActivity<'_> {
    pub fn message(&self) -> String {
        format!("{} {}", self.verb, self.target).trim().to_owned()
    }
    pub fn paint(&self, area: Rect, primary: &str, meta: &str, theme: &Theme, buf: &mut Buffer) {
        screen_frame::paint_context_bar(
            area,
            primary,
            meta,
            Some((&self.message(), self.kind, self.detail)),
            theme,
            buf,
        )
    }
}

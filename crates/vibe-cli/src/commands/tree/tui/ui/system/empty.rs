#![deny(unsafe_code)]
use super::*;
pub(crate) struct EmptyState;
impl EmptyState {
    pub fn paint(
        inner: Rect,
        message: &str,
        action_hint: Option<&str>,
        theme: &Theme,
        buf: &mut Buffer,
    ) {
        let a = inner.intersection(buf.area);
        if a.is_empty() {
            return;
        }
        let s = SystemStyle(theme);
        let y = a.y
            + a.height
                .saturating_sub(1 + u16::from(action_hint.is_some()))
                / 2;
        for (y, text) in (y..a.bottom()).zip(std::iter::once(message).chain(action_hint)) {
            let line = wrap::truncate_tail(text, a.width.into(), s.tier());
            buf.set_string(
                a.x + (a.width - cells(line.width())) / 2,
                y,
                line,
                s.muted(),
            );
        }
    }
}

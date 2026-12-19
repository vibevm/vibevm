#![deny(unsafe_code)]
use std::ops::Range;

// Only boundaries intersecting the layout window can affect this frame.
pub(crate) fn paragraph(
    line: usize,
    window: Range<usize>,
    blank: impl Fn(usize) -> bool,
) -> Range<usize> {
    let mut r = line..line + 1;
    if !blank(line) {
        while r.start > window.start && !blank(r.start - 1) {
            r.start -= 1;
        }
        while r.end < window.end && !blank(r.end) {
            r.end += 1;
        }
    }
    r
}

#![deny(unsafe_code)]
//! Display-state snapshot used by Zen to restore the widget chrome.
use super::{TextEditorWidget, WrapMode};

impl TextEditorWidget {
    pub(crate) fn display_state(&self) -> ([bool; 3], WrapMode, usize, u16) {
        (
            [
                self.show_gutter,
                self.show_right_margin,
                self.show_status_bar,
            ],
            self.wrap_mode,
            self.scroll_subrow,
            self.scroll_left,
        )
    }
    pub(crate) fn restore_display(
        &mut self,
        ([g, r, s], wrap, sub, left): ([bool; 3], WrapMode, usize, u16),
    ) {
        self.set_chrome(g, r, s);
        self.set_wrap_mode(wrap);
        self.scroll_subrow = sub;
        self.scroll_left = left;
    }
}

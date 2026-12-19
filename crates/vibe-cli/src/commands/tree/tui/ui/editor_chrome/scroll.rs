#![deny(unsafe_code)]
//! Scroll safety band («запас прокрутки», Vim `scrolloff`, VS Code
//! `cursorSurroundingLines`): the view moves only when the caret enters the
//! band, so a few rows around the caret stay visible.

/// Rows kept between the caret and the viewport edge:
/// `min(N, rows / 4, (rows − 1) / 2)`, so tiny panes degrade to plain follow.
#[must_use]
pub(crate) fn band(n: usize, rows: usize) -> usize {
    n.min(rows / 4).min(rows.saturating_sub(1) / 2)
}

/// New first visible row for a caret on visual row `caret` among `total` rows.
/// An already-good `start` is kept, so ordinary caret steps inside the view
/// never scroll.
#[must_use]
pub(crate) fn follow_caret(
    start: usize,
    caret: usize,
    rows: usize,
    total: usize,
    n: usize,
) -> usize {
    if rows == 0 {
        return start;
    }
    let band = band(n, rows);
    let caret = caret.min(total.saturating_sub(1));
    start
        .clamp(
            caret.saturating_sub(rows - 1 - band),
            caret.saturating_sub(band),
        )
        .min(total.saturating_sub(rows - band))
}

#[derive(Default)]
pub(crate) struct ScrollState {
    pub suppress_scroll_until_key: bool,
}
impl ScrollState {
    pub fn mouse_click(&mut self) {
        self.suppress_scroll_until_key = true;
    }
    pub fn key(&mut self) {
        self.suppress_scroll_until_key = false;
    }
    pub fn follow(&self, start: usize, caret: usize, rows: usize, total: usize, n: usize) -> usize {
        if self.suppress_scroll_until_key {
            start
        } else {
            follow_caret(start, caret, rows, total, n)
        }
    }
}

#[test]
fn click_freezes_scroll_until_key() {
    let mut state = ScrollState::default();
    state.mouse_click();
    assert_eq!(state.follow(10, 10, 20, 100, 3), 10);
    assert_eq!(state.follow(10, 29, 20, 100, 3), 10);
    state.key();
    assert_eq!(state.follow(10, 29, 20, 100, 3), 13);
}

/// Horizontal counterpart for unwrapped lines: first visible cell.
#[must_use]
pub(crate) fn follow_x(left: usize, x: usize, width: usize, n: usize) -> usize {
    if width == 0 {
        return left;
    }
    let band = n.min(width.saturating_sub(1) / 2);
    if x < left + band {
        x.saturating_sub(band)
    } else if x + band >= left + width {
        x + band + 1 - width
    } else {
        left
    }
}

/// PgUp/PgDn step: a page minus a two-row overlap, at least one row.
#[must_use]
pub(crate) fn page_step(rows: usize) -> usize {
    rows.saturating_sub(2).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn band_is_clamped_on_small_heights() {
        assert_eq!(band(3, 30), 3);
        assert_eq!(band(3, 8), 2);
        assert_eq!(band(3, 3), 0);
        assert_eq!(band(10, 20), 5);
        assert_eq!(band(0, 30), 0);
    }

    #[test]
    fn steps_inside_the_view_do_not_scroll() {
        // 20 rows, band 3: rows 3..=16 are free.
        for caret in 3..=16 {
            assert_eq!(follow_caret(0, caret, 20, 100, 3), 0, "{caret}");
        }
        assert_eq!(follow_caret(0, 17, 20, 100, 3), 1);
        assert_eq!(follow_caret(10, 12, 20, 100, 3), 9);
        assert_eq!(follow_caret(10, 40, 20, 100, 3), 24);
    }

    #[test]
    fn edges_of_the_document_clamp() {
        assert_eq!(follow_caret(5, 0, 20, 100, 3), 0);
        assert_eq!(follow_caret(0, 99, 20, 100, 3), 83);
        assert_eq!(follow_caret(0, 98, 20, 100, 3), 82);
        assert_eq!(follow_caret(70, 5, 20, 10, 3), 0);
    }

    #[test]
    fn horizontal_band_and_page_step() {
        assert_eq!(follow_x(0, 10, 40, 8), 0);
        assert_eq!(follow_x(0, 35, 40, 8), 4);
        assert_eq!(follow_x(20, 22, 40, 8), 14);
        assert_eq!(page_step(20), 18);
        assert_eq!(page_step(1), 1);
    }
}

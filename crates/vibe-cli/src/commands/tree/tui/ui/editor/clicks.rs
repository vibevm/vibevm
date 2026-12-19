#![deny(unsafe_code)]
use super::{Selection, TextEditorWidget};
use crate::commands::tree::tui::theme::Theme;
use ratatui_core::layout::Rect;
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Clicks {
    last: Option<(Instant, (u16, u16), usize)>,
    count: u8,
}
impl Clicks {
    fn register(&mut self, now: Instant, pos: (u16, u16), offset: usize) -> u8 {
        let repeat = self.last.is_some_and(|(then, xy, at)| {
            xy == pos
                && at == offset
                && now
                    .checked_duration_since(then)
                    .is_some_and(|gap| gap <= Duration::from_millis(400))
        });
        self.count = if repeat && self.count < 3 {
            self.count + 1
        } else {
            1
        };
        self.last = Some((now, pos, offset));
        self.count
    }
}
impl TextEditorWidget {
    pub(crate) fn click_at(
        &mut self,
        area: Rect,
        x: u16,
        y: u16,
        extend: bool,
        theme: &Theme,
    ) -> bool {
        self.click_at_time(area, (x, y), extend, theme, Instant::now())
    }
    fn click_at_time(
        &mut self,
        area: Rect,
        xy: (u16, u16),
        extend: bool,
        theme: &Theme,
        now: Instant,
    ) -> bool {
        let Some(pos) = self.hit_test(area, xy.0, xy.1, theme) else {
            self.clicks = Clicks::default();
            return false;
        };
        self.page.goal = None;
        self.page.scroll.mouse_click();
        self.preferred_col = None;
        let head = self.doc.line_col_to_char(pos.line, pos.col);
        let selection = if extend {
            self.clicks = Clicks::default();
            Selection {
                anchor: self.selections.primary().anchor,
                head,
            }
        } else {
            match self.clicks.register(now, xy, head) {
                2 => self.identifier_at(head),
                3 => Selection {
                    anchor: self.doc.line_to_char(pos.line),
                    head: self.doc.line_to_char(pos.line + 1),
                },
                _ => Selection::point(head),
            }
        };
        self.select(selection);
        true
    }
    fn identifier_at(&self, at: usize) -> Selection {
        let word = |c: char| c.is_alphanumeric() || c == '_';
        let rope = self.doc.rope();
        let mut chars = rope.chars_at(at);
        if !chars.next().is_some_and(word) {
            return Selection::point(at);
        }
        let mut before = rope.chars_at(at);
        let mut anchor = at;
        while before.prev().is_some_and(word) {
            anchor -= 1;
        }
        Selection {
            anchor,
            head: at + 1 + chars.take_while(|&c| word(c)).count(),
        }
    }
}
#[test]
fn timed_clicks_select_unicode_identifier_and_logical_line() {
    use crate::commands::tree::tui::theme::{PaletteName, Tier};
    let mut w = TextEditorWidget::from_str("x имя_12!\nlast");
    w.set_chrome(false, false, false);
    let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let start = Instant::now();
    for (ms, x, y, extend, expected) in [
        (0, 3, 0, false, ""),
        (100, 3, 0, false, "имя_12"),
        (200, 3, 0, false, "x имя_12!\n"),
        (250, 3, 0, false, ""),
        (900, 3, 0, false, ""),
        (950, 4, 0, false, ""),
        (960, 6, 0, true, "я_"),
        (970, 6, 0, false, ""),
        (980, 1, 1, false, ""),
        (990, 1, 1, false, "last"),
        (1000, 1, 1, false, "last"),
    ] {
        assert!(w.click_at_time(
            Rect::new(0, 0, 40, 5),
            (x, y),
            extend,
            &theme,
            start + Duration::from_millis(ms)
        ));
        assert_eq!(w.selected_raw_text(), expected, "{ms}");
    }
}

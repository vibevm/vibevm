#![deny(unsafe_code)]
use super::*;
use std::fmt::Write;
fn ink(out: &mut String, prefix: u8, color: Color) {
    match color {
        Color::Default => (),
        Color::Indexed(i) => write!(out, ";{prefix};5;{i}").unwrap(),
        Color::Rgb(r, g, b) => write!(out, ";{prefix};2;{r};{g};{b}").unwrap(),
    }
}
impl Terminal {
    /// A replayable screen for a local interactive viewer. Do not replay queries or clipboard events.
    pub fn frame(&self) -> String {
        let g = self.grid();
        let mut out = String::new();
        let mut last = Style::default();
        for (i, row) in g.rows.iter().enumerate() {
            write!(out, "\x1b[{};1H", i + 1).unwrap();
            encode_row(&mut out, &mut last, row);
        }
        let m = self.modes();
        for (on, code) in [
            (m.bracketed_paste, 2004),
            (m.application_cursor, 1),
            (m.cursor_hidden, 25),
            (m.sgr_mouse, 1006),
            (m.mouse != 0, m.mouse),
        ] {
            if on {
                write!(out, "\x1b[?{code}{}", if code == 25 { 'l' } else { 'h' }).unwrap();
            }
        }
        write!(out, "\x1b[0m\x1b[{};{}H", g.y + 1, g.x + 1).unwrap();
        out
    }
}
#[test]
fn frame_keeps_color_and_input_modes() {
    let mut t = Terminal::new(80, 24, 0);
    t.feed(b"\x1b[?2004h\x1b[31mred");
    let mut copy = Terminal::new(80, 24, 0);
    copy.replay(t.frame().as_bytes());
    assert!(copy.modes().bracketed_paste);
    assert_eq!(t.grid().rows[0].cells, copy.grid().rows[0].cells);
}

fn encode_row(mut out: &mut String, last: &mut Style, row: &Row) {
    for c in &row.cells {
        if c.continuation {
            continue;
        }
        let a = c.style;
        if a != *last {
            out.push_str("\x1b[0");
            for (on, code) in [
                (a.bold, 1),
                (a.dim, 2),
                (a.italic, 3),
                (a.underline, 4),
                (a.reverse, 7),
                (a.strike, 9),
            ] {
                if on {
                    write!(out, ";{code}").unwrap();
                }
            }
            ink(&mut out, 38, a.fg);
            ink(&mut out, 48, a.bg);
            out.push('m');
            *last = a;
        }
        if let Some(link) = &c.link
            && !link.chars().any(char::is_control)
        {
            write!(out, "\x1b]8;;{link}\x07").unwrap();
        }
        out.push_str(if c.text.is_empty() { " " } else { &c.text });
        if c.link.is_some() {
            out.push_str("\x1b]8;;\x07");
        }
    }
}
impl Terminal {
    pub fn recent_history(&self, budget: usize) -> Vec<(String, bool)> {
        let mut rows = Vec::new();
        let mut remaining = budget.min(256 * 1024);
        for row in self.grid().history.iter().rev().take(500) {
            let mut text = String::new();
            encode_row(&mut text, &mut Style::default(), row);
            let cost = serde_json::to_vec(&text)
                .map_or(usize::MAX, |v| v.len())
                .saturating_add(12);
            if cost > remaining {
                break;
            }
            remaining -= cost;
            rows.push((text, row.wrapped));
        }
        rows.reverse();
        rows
    }
    pub fn restore_history(&mut self, rows: Vec<(String, bool)>, limit: usize) {
        let mut history = VecDeque::new();
        for (text, wrapped) in rows.into_iter().rev().take(limit.min(500)) {
            let mut t = Self::new(self.grid().cols, 1, 0);
            t.replay(text.as_bytes());
            let mut row = t.state.grid.rows.pop().unwrap();
            row.wrapped = wrapped;
            history.push_front(row);
        }
        self.state.grid.history = history;
        self.state.grid.recount_history();
    }
}
#[test]
fn reopen_history() {
    let mut t = Terminal::new(8, 2, 5);
    t.feed(b"first row\r\nsecond\r\nlast");
    let mut u = Terminal::new(8, 2, 5);
    u.replay(t.frame().as_bytes());
    u.restore_history(t.recent_history(4096), 5);
    assert_eq!(u.grid().clean_copy(), t.grid().clean_copy());
    assert!(t.recent_history(1).is_empty());
}

impl Terminal {
    pub fn restore_wraps(&mut self, flags: &[bool]) {
        for (row, flag) in self.state.grid.rows.iter_mut().zip(flags) {
            row.wrapped = *flag;
        }
    }
}

#[test]
fn image_follows_history() {
    let mut t = Terminal::new(12, 2, 8);
    t.feed(b"\x1b]1337;File=inline=1:iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jRZkAAAAASUVORK5CYII=\x07\r\nnext\r\nlast");
    assert_eq!(t.image(), Some((0, -1, 1, 1)));
}

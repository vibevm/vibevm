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
            for c in &row.cells {
                if c.continuation {
                    continue;
                }
                let a = c.style;
                if a != last {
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
                    last = a;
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

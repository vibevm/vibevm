#![deny(unsafe_code)]
use std::io;
use vibe_agents::term::{Grid, Terminal};
pub const MAX: usize = 16 * 1024 * 1024;
#[derive(Clone, Copy, Debug)]
pub struct Selection(pub (usize, usize), pub (usize, usize));
impl Selection {
    pub fn word(g: &Grid, (y, x): (usize, usize), separators: &str) -> Self {
        let point = Self((y, x), (y, x));
        let Some(row) = g.rows.get(y) else {
            return point;
        };
        let separators = if separators.is_empty() {
            " ()[]{}',\"`"
        } else {
            separators
        };
        let word = |i: usize| {
            row.cells.get(i).is_some_and(|c| {
                c.continuation
                    || (!c.text.is_empty() && !c.text.contains(|ch| separators.contains(ch)))
            })
        };
        if !word(x) {
            return point;
        }
        let (mut start, mut end) = (x, x);
        while start > 0 && word(start - 1) {
            start -= 1;
        }
        while word(end + 1) {
            end += 1;
        }
        Self((y, start), (y, end))
    }
    pub fn contains(self, y: usize, x: usize) -> bool {
        (self.0.min(self.1)..=self.0.max(self.1)).contains(&(y, x))
    }
    pub fn text(self, g: &Grid, screen: bool, trim: bool) -> Option<String> {
        let mut lines = vec![];
        let mut total = 0;
        let mut gutter = usize::MAX;
        let mut continuation = false;
        for (y, r) in g.rows.iter().enumerate() {
            if y < self.0.min(self.1).0 || y > self.0.max(self.1).0 {
                continue;
            }
            let mut s = String::new();
            for (x, c) in r.cells.iter().enumerate() {
                if self.contains(y, x) && !c.continuation {
                    if c.text.is_empty() {
                        s.push(' ')
                    } else {
                        s.push_str(&c.text)
                    }
                }
            }
            if screen || !r.wrapped {
                s.truncate(s.trim_end().len());
            }
            total += s.len() + usize::from(!lines.is_empty());
            if total > MAX {
                return None;
            }
            if !continuation && !s.trim().is_empty() {
                gutter = gutter.min(s.len() - s.trim_start_matches(' ').len())
            }
            lines.push((s, r.wrapped, continuation));
            continuation = !screen && r.wrapped;
        }
        let mut out = String::new();
        let mut join = true;
        for (s, wrapped, continued) in lines {
            if !join {
                out.push('\n')
            }
            out.push_str(if !continued && (!screen || trim) {
                &s[gutter.min(s.len())..]
            } else {
                &s
            });
            join = !screen && wrapped
        }
        Some(out)
    }
}
pub fn paste(t: &Terminal, s: &str, forced: bool) -> Result<Vec<Vec<u8>>, &'static str> {
    if s.len() > MAX {
        return Err("text-too-large");
    }
    if forced {
        return Ok(t.paste_forced(s, true));
    }
    let s = s
        .replace(['\x1b', '\u{9b}'], "␛")
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let mut payload = if t.modes().win32_input_mode {
        s.replace('\n', "\x1b\r")
    } else {
        s.replace('\n', "\r")
    };
    if t.modes().bracketed_paste && !t.modes().win32_input_mode {
        payload = format!("\x1b[200~{payload}\x1b[201~")
    }
    if payload.len() <= 65536 {
        return Ok(vec![payload.into_bytes()]);
    }
    let mut chunks = vec![];
    let mut rest = payload.as_str();
    while !rest.is_empty() {
        let mut n = rest.floor_char_boundary(16384.min(rest.len()));
        if rest[..n].ends_with('\x1b') {
            n -= 1
        }
        chunks.push(rest.as_bytes()[..n].to_vec());
        rest = &rest[n..]
    }
    Ok(chunks)
}
pub fn quote(s: &str, wsl: bool) -> io::Result<String> {
    if s.chars().any(char::is_control) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut s = s.to_string();
    if wsl {
        s = s.replace('\\', "/");
        if s.as_bytes().get(1) == Some(&b':') && s.as_bytes()[0].is_ascii_alphabetic() {
            s = format!("/mnt/{}{}", s[..1].to_lowercase(), &s[2..])
        } else if let Some(t) = s
            .strip_prefix("//wsl.localhost/")
            .or_else(|| s.strip_prefix("//wsl$/"))
        {
            s = format!(
                "/{}",
                t.split_once('/').ok_or(io::ErrorKind::InvalidInput)?.1
            )
        }
    }
    Ok(format!(
        "'{}' ",
        s.replace('\'', if cfg!(windows) && !wsl { "''" } else { "'\\''" })
    ))
}
#[test]
fn clipboard() {
    let mut t = Terminal::new(8, 3, 10);
    t.feed(b"  abcdef  gh\r\n  kl\x1b[?2004h");
    let s = Selection((0, 0), (2, 7));
    assert_eq!(s.text(t.grid(), true, true).unwrap(), "abcdef\ngh\nkl");
    assert_eq!(s.text(t.grid(), false, true).unwrap(), "abcdef  gh\nkl");
    let p = paste(&t, "a\r\nb\x1b[201~", false).unwrap();
    assert_eq!(p.concat(), "\x1b[200~a\rb␛[201~\x1b[201~".as_bytes());
    assert!(
        paste(&t, &"我".repeat(30000), false)
            .unwrap()
            .iter()
            .all(|c| c.len() <= 16384 && std::str::from_utf8(c).is_ok())
    );
    assert_eq!(quote(r"C:\dir a\b", true).unwrap(), "'/mnt/c/dir a/b' ")
}

#[test]
fn viewport_copy_and_link() {
    let mut t = Terminal::new(32, 2, 20);
    t.feed(b"  src/main.rs:88:3\r\n  second\r\nnow\r\nlive");
    let g = t.grid().viewport(2);
    let sel = Selection((0, 0), (1, 31));
    for trim in [true, false] {
        assert_eq!(
            sel.text(&g, false, trim).unwrap(),
            "src/main.rs:88:3\nsecond"
        );
    }
    assert_eq!(
        sel.text(&g, true, true).unwrap(),
        "src/main.rs:88:3\nsecond"
    );
    assert_eq!(
        sel.text(&g, true, false).unwrap(),
        "  src/main.rs:88:3\n  second"
    );
    assert_eq!(super::links::at(&g, 3, 0).unwrap(), "src/main.rs:88:3");
}
#[test]
fn no_indent_on_continuation() {
    let mut t = Terminal::new(8, 3, 10);
    t.feed(b"  abcdefgh\r\n  kl");
    assert_eq!(
        Selection((0, 0), (2, 7))
            .text(t.grid(), false, false)
            .unwrap(),
        "abcdefgh\nkl"
    );
}

#[test]
fn win32_paste_requires_explicit_force_for_brackets() {
    let mut t = Terminal::new(10, 4, 0);
    t.feed(b"\x1b[?2004h\x1b[?9001h");
    assert_eq!(paste(&t, "a\nb", false).unwrap().concat(), b"a\x1b\rb");
    assert_eq!(
        paste(&t, "a\nb", true).unwrap().concat(),
        b"\x1b[200~a\nb\x1b[201~"
    );
}

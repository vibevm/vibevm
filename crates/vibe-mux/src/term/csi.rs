#![deny(unsafe_code)]
use super::*;

impl State {
    fn mode(&mut self, n: u16, on: bool) {
        match n {
            1 => self.modes.application_cursor = on,
            25 => self.modes.cursor_hidden = !on,
            1000 | 1002 | 1003 => self.modes.mouse = if on { n } else { 0 },
            1006 => self.modes.sgr_mouse = on,
            1004 => self.modes.focus_events = on,
            2004 => self.modes.bracketed_paste = on,
            9001 => self.modes.win32_input_mode = on,
            2026 => {
                if on {
                    self.sync.get_or_insert((Instant::now(), 0));
                } else {
                    self.sync = None
                }
            }
            47 | 1047 | 1049 if on != self.alt => {
                self.alt = on;
                std::mem::swap(&mut self.grid, &mut self.other);
                if on && n == 1049 {
                    self.grid = Grid::new(self.grid.cols, self.grid.rows.len(), 0)
                }
            }
            _ => (),
        }
    }
    pub(super) fn csi(&mut self, p: &Params, i: &[u8], ignore: bool, c: char) {
        if ignore {
            return;
        }
        let args: Vec<_> = p.iter().map(|a| a[0]).collect();
        let n = args.first().copied().unwrap_or(0);
        let k = n.max(1) as usize;
        let g = &mut self.grid;
        let h = g.rows.len();
        let col = args.get(1).copied().unwrap_or(0).max(1) as usize;
        match (i, c) {
            (b"", 't') => {
                let (x, y) = self.pixels;
                let (code, rows, cols) = match n {
                    14 => (4, usize::from(y), usize::from(x)),
                    16 => (6, usize::from(y) / h, usize::from(x) / g.cols),
                    18 => (8, h, g.cols),
                    _ => return,
                };
                self.send(&format!("\x1b[{code};{rows};{cols}t"));
            }
            (b">", 'q') if n == 0 => self.send(&format!("\x1bP>|{}\x1b\\", self.config.xtversion)),
            (b"", 'c') if n == 0 => self.send(self.config.da1_override.unwrap_or("\x1b[?1;2c")),
            (b"?", 'u') if self.query_suffix == b'?' => {
                let f = g.flags();
                self.send(&format!("\x1b[?{f}u"))
            }
            (b"", 'n') if n == 6 => {
                let (r, x) = (g.y + 1, (g.x + 1).min(g.cols));
                self.send(&format!("\x1b[{r};{x}R"))
            }
            (b"?$", 'p') => {
                let v = if n != 2026 {
                    0
                } else if self
                    .sync
                    .is_some_and(|(t, _)| t.elapsed() < Duration::from_millis(150))
                {
                    1
                } else {
                    2
                };
                self.send(&format!("\x1b[?{n};{v}$y"))
            }
            (b"?", 'h' | 'l') => {
                for a in args {
                    self.mode(a, c == 'h')
                }
            }
            (b" ", 'q') => self.modes.cursor_shape = n,
            (b"=", 'u') => {
                if let Some(flags) = g.keyboard.last_mut() {
                    *flags = match col {
                        1 => n,
                        2 => *flags | n,
                        3 => *flags & !n,
                        _ => *flags,
                    }
                }
            }
            (b">", 'u') => {
                if g.keyboard.len() == 32 {
                    g.keyboard.remove(1);
                }
                g.keyboard.push(n)
            }
            (b"<", 'u') => g
                .keyboard
                .truncate(g.keyboard.len().saturating_sub(k).max(1)),
            (b"", 'H' | 'f') => {
                g.y = k.min(h) - 1;
                g.x = col.min(g.cols) - 1
            }
            (b"", 'G' | '`') => g.x = k.min(g.cols) - 1,
            (b"", 'd') => g.y = k.min(h) - 1,
            (b"", 'A') => g.y = g.y.saturating_sub(k),
            (b"", 'B') => g.y = (g.y + k).min(h - 1),
            (b"", 'C') => g.x = (g.x + k).min(g.cols - 1),
            (b"", 'D') => g.x = g.x.saturating_sub(k),
            (b"", 's') => g.save(),
            (b"", 'u') => g.restore(),
            (b"", 'J' | 'K') => g.erase(c == 'J', n as usize),
            (b"", 'r') => {
                let bottom = args.get(1).filter(|x| **x != 0).map_or(h, |x| *x as usize);
                if k < bottom && bottom <= h {
                    g.top = k - 1;
                    g.bottom = bottom - 1;
                    g.x = 0;
                    g.y = 0
                }
            }
            (b"", 'S' | 'T') => {
                for _ in 0..k.min(h) {
                    g.scroll(c == 'T')
                }
            }
            (b"", 'm') => sgr(&mut g.style, &args),
            _ => (),
        }
    }
}
fn sgr(s: &mut Style, args: &[u16]) {
    let mut a = args.iter().copied();
    while let Some(n) = a.next() {
        match n {
            0 => *s = Style::default(),
            1 => s.bold = true,
            2 => s.dim = true,
            3 | 23 => s.italic = n == 3,
            4 | 24 => s.underline = n == 4,
            7 | 27 => s.reverse = n == 7,
            9 | 29 => s.strike = n == 9,
            22 => {
                s.bold = false;
                s.dim = false
            }
            39 => s.fg = Color::Default,
            49 => s.bg = Color::Default,
            30..=37 | 90..=97 => s.fg = Color::Indexed(if n < 90 { n - 30 } else { n - 82 } as u8),
            40..=47 | 100..=107 => {
                s.bg = Color::Indexed(if n < 100 { n - 40 } else { n - 92 } as u8)
            }
            38 | 48 => {
                let color = match a.next() {
                    Some(5) => a.next().map(|v| Color::Indexed(v as u8)),
                    Some(2) => match (a.next(), a.next(), a.next()) {
                        (Some(r), Some(g), Some(b)) => Some(Color::Rgb(r as u8, g as u8, b as u8)),
                        _ => None,
                    },
                    _ => None,
                };
                if let Some(color) = color {
                    if n == 38 { s.fg = color } else { s.bg = color }
                }
            }
            _ => (),
        }
    }
}

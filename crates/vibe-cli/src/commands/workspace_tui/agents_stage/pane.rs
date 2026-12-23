#![deny(unsafe_code)]
use super::copy::Selection;
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
};
use ratatui_crossterm::crossterm::event::{
    KeyCode as K, KeyEvent, KeyEventKind, KeyModifiers as M,
};
use serde::{Deserialize, Serialize};
use vibe_agents::term::{Color as Ink, Terminal, input::Key};
#[derive(Clone, Serialize, Deserialize)]
pub struct Appearance {
    pub inactive_dim: bool,
    pub cursor: u16,
    pub blink: bool,
    pub bright: Option<bool>,
}
impl Default for Appearance {
    fn default() -> Self {
        Self {
            inactive_dim: true,
            cursor: 2,
            blink: true,
            bright: None,
        }
    }
}
#[derive(Default, Clone, Copy)]
pub enum Notice {
    #[default]
    None,
    Skipped,
    Lost,
}
#[derive(Default)]
pub struct Display {
    pub cropped: bool,
    pub notice: Notice,
    pub images: Vec<(u16, u16, u32, u32)>,
    pub selection: Option<Selection>,
    pub scroll: usize,
}
fn color(c: Ink) -> Color {
    match c {
        Ink::Default => Color::Reset,
        Ink::Indexed(n) => Color::Indexed(n),
        Ink::Rgb(r, g, b) => Color::Rgb(r, g, b),
    }
}
impl Display {
    pub fn draw(
        &self,
        t: &Terminal,
        buf: &mut Buffer,
        r: Rect,
        appearance: &Appearance,
        focused: bool,
        ascii: bool,
        ru: bool,
    ) {
        let mut r = r.intersection(buf.area);
        let g = t.grid();
        let banner = if self.cropped {
            Some(if ru {
                "Размер задаёт другое окно · взять"
            } else {
                "Sized by another window · take"
            })
        } else {
            match self.notice {
                Notice::Skipped => Some(if ru {
                    "Часть вывода пропущена: восстановить её с хоста не удалось."
                } else {
                    "Some output was skipped: it could not be recovered from the host."
                }),
                Notice::Lost => Some(if ru {
                    "Историю этого терминала не удалось восстановить с хоста."
                } else {
                    "This terminal's history could not be restored from its host."
                }),
                _ => None,
            }
        };
        if let Some(text) = banner
            && r.height > 0
        {
            buf.set_stringn(
                r.x,
                r.y,
                text,
                r.width as usize,
                Style::default().fg(Color::Yellow),
            );
            r.y += 1;
            r.height -= 1;
        }
        let skip = g.history.len().saturating_sub(self.scroll);
        for (y, row) in g
            .history
            .iter()
            .chain(&g.rows)
            .skip(skip)
            .take(r.height as usize)
            .enumerate()
        {
            for (x, c) in row.cells.iter().take(r.width as usize).enumerate() {
                if c.continuation {
                    continue;
                }
                let s = c.style;
                let mut fg = color(s.fg);
                if s.bold
                    && appearance.bright == Some(true)
                    && let Color::Indexed(n @ 0..=7) = fg
                {
                    fg = Color::Indexed(n + 8)
                }
                let mut style = Style::default().fg(fg).bg(color(s.bg));
                for (flag, on) in [
                    (Modifier::BOLD, s.bold),
                    (
                        Modifier::DIM,
                        s.dim || (!focused && appearance.inactive_dim),
                    ),
                    (Modifier::ITALIC, s.italic),
                    (Modifier::UNDERLINED, s.underline),
                    (Modifier::CROSSED_OUT, s.strike),
                    (
                        Modifier::REVERSED,
                        s.reverse ^ self.selection.is_some_and(|sel| sel.contains(y, x)),
                    ),
                ] {
                    if on {
                        style = style.add_modifier(flag)
                    } else {
                        style = style.remove_modifier(flag)
                    }
                }
                let mut symbol = if c.text.is_empty() {
                    " "
                } else if ascii && !c.text.is_ascii() {
                    "?"
                } else {
                    &c.text
                };
                if x + 1 == r.width as usize && row.cells.get(x + 1).is_some_and(|c| c.continuation)
                {
                    symbol = " "
                }
                if focused && self.scroll == 0 && !t.modes().cursor_hidden && (g.x, g.y) == (x, y) {
                    let shape = t.modes().cursor_shape;
                    let blink = if shape == 0 {
                        appearance.blink
                    } else {
                        shape % 2 == 1
                    };
                    if blink {
                        style = style.add_modifier(Modifier::SLOW_BLINK)
                    }
                    match if shape == 0 { appearance.cursor } else { shape } {
                        3 | 4 => style = style.add_modifier(Modifier::UNDERLINED),
                        5 | 6 => symbol = if ascii { "|" } else { "▏" },
                        _ => style = style.add_modifier(Modifier::REVERSED),
                    }
                }
                buf[(r.x + x as u16, r.y + y as u16)]
                    .set_symbol(symbol)
                    .set_style(style);
            }
        }
        for &(x, y, w, h) in &self.images {
            if x < r.width && y < r.height {
                let label = if ascii {
                    format!("[image {w}x{h} - open]")
                } else if ru {
                    format!("[изображение {w}×{h} · открыть]")
                } else {
                    format!("[image {w}×{h} · open]")
                };
                buf.set_stringn(
                    r.x + x,
                    r.y + y,
                    label,
                    (r.width - x) as usize,
                    Style::default().fg(Color::Cyan),
                );
            }
        }
    }
}
pub fn encode(t: &Terminal, k: KeyEvent) -> String {
    let shift = k.modifiers.contains(M::SHIFT);
    let alt = k.modifiers.contains(M::ALT);
    let ctrl = k.modifiers.contains(M::CONTROL);
    let release = k.kind == KeyEventKind::Release;
    let (ch, vk) = match k.code {
        K::Char(c) => (
            c,
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase() as u16
            } else {
                0
            },
        ),
        K::Enter => ('\r', 13),
        K::Tab | K::BackTab => ('\t', 9),
        K::Backspace => ('\x7f', 8),
        K::Esc => ('\x1b', 27),
        K::Left => ('\0', 37),
        K::Right => ('\0', 39),
        K::Up => ('\0', 38),
        K::Down => ('\0', 40),
        K::Home => ('\0', 36),
        K::End => ('\0', 35),
        K::Null => ('\0', 0),
        code => {
            let (vk, num) = match code {
                K::Insert => (45, 2),
                K::Delete => (46, 3),
                K::PageUp => (33, 5),
                K::PageDown => (34, 6),
                K::F(n @ 1..=12) => (
                    111 + n as u16,
                    [11, 12, 13, 14, 15, 17, 18, 19, 20, 21, 23, 24][n as usize - 1],
                ),
                _ => return String::new(),
            };
            if !t.modes().win32_input_mode {
                if release {
                    return String::new();
                }
                let m = 1 + u8::from(shift) + 2 * u8::from(alt) + 4 * u8::from(ctrl);
                if let K::F(n @ 1..=4) = code {
                    let c = (b'P' + n - 1) as char;
                    return if m == 1 {
                        format!("\x1bO{c}")
                    } else {
                        format!("\x1b[1;{m}{c}")
                    };
                }
                return if m == 1 {
                    format!("\x1b[{num}~")
                } else {
                    format!("\x1b[{num};{m}~")
                };
            }
            ('\0', vk)
        }
    };
    if k.code == K::BackTab && !t.modes().win32_input_mode && t.grid().flags() == 0 {
        return if release {
            String::new()
        } else {
            "\x1b[Z".into()
        };
    }
    t.key(Key {
        ch,
        vk,
        shift,
        alt,
        ctrl,
        release,
        ..Default::default()
    })
}
#[test]
fn render_and_encode() {
    let mut t = Terminal::new(40, 8, 4);
    t.feed("\x1b[38;2;1;2;3m我\x1b[38;5;123ma".as_bytes());
    let r = Rect::new(1, 2, 40, 8);
    let mut b = Buffer::empty(r);
    Display::default().draw(&t, &mut b, r, &Appearance::default(), false, false, false);
    assert_eq!(b[(1, 2)].fg, Color::Rgb(1, 2, 3));
    assert_eq!(b[(3, 2)].fg, Color::Indexed(123));
    assert!(b[(3, 2)].modifier.contains(Modifier::DIM));
    assert_eq!(encode(&t, KeyEvent::new(K::Left, M::ALT)), "\x1b[1;3D");
    assert_eq!(encode(&t, KeyEvent::new(K::F(8), M::NONE)), "\x1b[19~")
}

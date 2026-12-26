#![deny(unsafe_code)]
use super::copy::Selection;
#[cfg(test)]
use crate::commands::tree::tui::snapshot::terminal_ink;
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Modifier, Style},
};
use ratatui_crossterm::crossterm::event::{
    KeyCode as K, KeyEvent, KeyEventKind, KeyModifiers as M,
};
use serde::{Deserialize, Serialize};
#[cfg(test)]
use vibe_agents::term::Color as Ink;
use vibe_agents::term::{Terminal, input::Key};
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
            bright: Some(true),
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
    pub clip: bool,
    pub palette: super::terminal_options::Palette,
    pub bell_serial: u64,
    pub bell_until: Option<std::time::Instant>,
    pub last_click: Option<(usize, usize, std::time::Instant)>,
    pub word_selected: bool,
    pub cropped: bool,
    pub notice: Notice,
    pub images: Vec<(u16, i32, u32, u32)>,
    pub selection: Option<Selection>,
    pub fast_remainder: f64,
    pub normal_remainder: f64,
    pub scroll: usize,
    pub global: Option<vibe_agents::term::PaneSearch>,
    pub find: Option<vibe_agents::term::PaneSearch>,
}
use crate::commands::tree::tui::snapshot::{TERMINAL_DIM, TERMINAL_IMAGE, TERMINAL_NOTICE};
impl Display {
    pub fn click(&mut self, g: &vibe_agents::term::Grid, pos: (usize, usize), separators: &str) {
        self.word_selected = self
            .last_click
            .take()
            .is_some_and(|(y, x, at)| (y, x) == pos && at.elapsed().as_millis() <= 400);
        self.selection = Some(if self.word_selected {
            Selection::word(g, pos, separators)
        } else {
            self.last_click = Some((pos.0, pos.1, std::time::Instant::now()));
            Selection(pos, pos)
        });
    }
    pub fn apply_settings(&mut self, settings: &super::settings::Settings, serial: u64) {
        self.clip = !settings.wrap;
        if !settings.bell {
            self.bell_until = None;
        } else if serial != self.bell_serial && serial != 0 {
            self.bell_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(2));
        }
        self.bell_serial = serial;
    }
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
        buf.set_style(r, Style::reset());
        let banner = if self
            .bell_until
            .is_some_and(|until| until > std::time::Instant::now())
        {
            Some(if ru { "! Звонок" } else { "! Bell" })
        } else if self.cropped {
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
                if ascii {
                    Style::reset().add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(TERMINAL_NOTICE)
                },
            );
            r.y += 1;
            r.height -= 1;
        }
        let skip = g.history.len().saturating_sub(self.scroll);
        let mut continuation = false;
        for (y, row) in g
            .history
            .iter()
            .chain(&g.rows)
            .skip(skip)
            .take(r.height as usize)
            .enumerate()
        {
            let hide = self.clip && continuation;
            continuation = row.wrapped;
            if hide {
                continue;
            }
            // Rows are sparse: the cursor often sits just past the last printed cell.
            let blank = vibe_agents::term::Cell::default();
            let width = row
                .cells
                .len()
                .max(if focused && y == g.y { g.x + 1 } else { 0 });
            for x in 0..width.min(g.cols).min(r.width as usize) {
                let c = row.cells.get(x).unwrap_or(&blank);
                if c.continuation {
                    continue;
                }
                let s = c.style;
                let mut style = if ascii {
                    Style::reset()
                } else {
                    let (fg, bg) =
                        self.palette
                            .colors(s.fg, s.bg, s.bold && appearance.bright == Some(true));
                    Style::default().fg(fg).bg(bg)
                };
                for (flag, on) in [
                    (Modifier::BOLD, s.bold),
                    (
                        TERMINAL_DIM,
                        !ascii && (s.dim || (!focused && appearance.inactive_dim)),
                    ),
                    (Modifier::ITALIC, !ascii && s.italic),
                    (Modifier::UNDERLINED, s.underline),
                    (Modifier::CROSSED_OUT, !ascii && s.strike),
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
                if let Some(find) = self.find.as_ref().or(self.global.as_ref()) {
                    let i = find.matches.partition_point(|&(line, _, end)| {
                        line < skip + y || line == skip + y && end <= x
                    });
                    if find
                        .matches
                        .get(i)
                        .is_some_and(|&(line, start, _)| line == skip + y && start <= x)
                    {
                        style = style.add_modifier(if find.active == Some(i) {
                            Modifier::REVERSED
                        } else {
                            Modifier::UNDERLINED
                        });
                    }
                }
                let mut symbol = if c.text.is_empty() { " " } else { &c.text };
                if ascii {
                    symbol = match symbol {
                        "⎇" => "#",
                        "↩" => "<",
                        other => other,
                    };
                }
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
                    if blink && !ascii {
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
            let Ok(y) = usize::try_from(y + self.scroll.min(g.history.len()) as i32) else {
                continue;
            };
            if x < r.width && y < usize::from(r.height) {
                let y = y as u16;
                let label = image_label(w, h, ru, ascii);
                buf.set_stringn(
                    r.x + x,
                    r.y + y,
                    label,
                    (r.width - x) as usize,
                    if ascii {
                        Style::reset().add_modifier(Modifier::UNDERLINED)
                    } else {
                        Style::default().fg(TERMINAL_IMAGE)
                    },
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
    assert_eq!(b[(1, 2)].fg, terminal_ink(Ink::Rgb(1, 2, 3), false));
    assert_eq!(b[(3, 2)].fg, terminal_ink(Ink::Indexed(123), false));
    assert!(b[(3, 2)].modifier.contains(TERMINAL_DIM));
    assert_eq!(encode(&t, KeyEvent::new(K::Left, M::ALT)), "\x1b[1;3D");
    assert_eq!(encode(&t, KeyEvent::new(K::F(8), M::NONE)), "\x1b[19~")
}

fn image_label(w: u32, h: u32, ru: bool, ascii: bool) -> String {
    let (times, sep) = if ascii { ("x", "-") } else { ("×", "·") };
    if ru {
        format!("[изображение {w}{times}{h} {sep} открыть]")
    } else {
        format!("[image {w}{times}{h} {sep} open]")
    }
}
#[test]
fn image_labels() {
    assert_eq!(
        image_label(2, 3, true, false),
        "[изображение 2×3 · открыть]"
    );
    assert_eq!(image_label(2, 3, false, false), "[image 2×3 · open]");
    assert_eq!(image_label(2, 3, true, true), "[изображение 2x3 - открыть]");
    assert_eq!(image_label(2, 3, false, true), "[image 2x3 - open]");
}

#[test]
fn t0_monochrome_drops_cell_colors_and_keeps_emphasis() {
    use ratatui_core::style::Color;
    let mut t = Terminal::new(32, 6, 4);
    t.feed(
        b"\x1b[38;2;170;225;190;48;2;12;34;56;1mA\x1b[0;38;5;208;4mB\x1b[0;38;2;99;88;77;7mC\x1b[0;2;3;9mD",
    );
    let r = Rect::new(0, 0, 32, 6);
    let mut b = Buffer::empty(r);
    b.set_style(
        r,
        Style::default()
            .fg(Color::Rgb(10, 20, 30))
            .bg(Color::Indexed(42)),
    );
    let display = Display {
        cropped: true,
        images: vec![(0, 2, 16, 9)],
        ..Default::default()
    };
    display.draw(&t, &mut b, r, &Appearance::default(), true, true, true);
    for cell in &b.content {
        assert_eq!(cell.fg, Color::Reset);
        assert_eq!(cell.bg, Color::Reset);
        assert!(
            (cell.modifier - (Modifier::BOLD | Modifier::UNDERLINED | Modifier::REVERSED))
                .is_empty(),
            "unexpected modifier in T0: {:?}",
            cell.modifier
        );
    }
    assert_eq!(b[(0, 1)].modifier, Modifier::BOLD);
    assert_eq!(b[(1, 1)].modifier, Modifier::UNDERLINED);
    assert_eq!(b[(2, 1)].modifier, Modifier::REVERSED);
    assert_eq!(b[(3, 1)].modifier, Modifier::empty());
}

#[cfg(test)]
mod effects {
    use super::super::settings::Settings;
    use super::*;
    #[test]
    fn live_double_click_uses_current_separators() {
        let mut s = Settings::default();
        let mut d = Display::default();
        let mut t = Terminal::new(30, 4, 0);
        t.feed(b"foo.bar baz");
        for want in ["foo.bar", "bar"] {
            for _ in 0..2 {
                d.click(t.grid(), (0, 5), &s.separators);
            }
            assert_eq!(
                d.selection.unwrap().text(t.grid(), false, false).unwrap(),
                want
            );
            s.separators.push('.');
        }
    }
    #[test]
    fn scrollback_is_independent_of_shell_history() {
        let mut s = Settings::default();
        s.scrollback = 2;
        for expected in [2, 2] {
            let mut t = Terminal::new(20, 3, s.history_capacity());
            t.feed(b"a\r\nb\r\nc\r\nd\r\ne\r\nf");
            assert_eq!(t.grid().history.len(), expected);
            s.history = false;
        }
    }
    #[test]
    fn wrap_or_clip_soft_continuation() {
        let mut s = Settings::default();
        let mut d = Display::default();
        let mut t = Terminal::new(20, 4, 0);
        t.feed(b"01234567890123456789x");
        let r = Rect::new(0, 0, 20, 4);
        for want in ["x", " "] {
            let mut b = Buffer::empty(r);
            d.apply_settings(&s, 0);
            d.draw(&t, &mut b, r, &s.appearance, false, false, false);
            assert_eq!(b[(0, 1)].symbol(), want);
            s.wrap = false;
        }
    }
    #[test]
    fn bell_event_is_suppressed_or_shown() {
        let mut t = Terminal::new(20, 4, 0);
        let mut s = Settings::default();
        let mut d = Display::default();
        for serial in 1..=2 {
            t.feed(b"\x07");
            assert!(
                t.events()
                    .any(|e| matches!(e, vibe_agents::term::Event::Bell))
            );
            d.apply_settings(&s, serial);
            assert_eq!(d.bell_until.is_some(), s.bell);
            s.bell = true;
        }
    }
}

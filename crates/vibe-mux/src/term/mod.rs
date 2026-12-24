#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A12-term-emulator#grid");
mod frame;
mod grid;
pub mod images;
pub mod osc133;
pub mod osc52;
pub use osc52::Osc52Write;
pub use osc133::ShellMark;
#[derive(Default, Copy, Clone, Debug, PartialEq, Eq)]
pub enum QueryPolicy {
    #[default]
    Reply,
    Silent,
}
pub mod theme;
pub trait OscExtension: Send {
    fn handle(&mut self, code: u16, body: &str, bell: bool) -> OscAction;
}
pub enum OscAction {
    Ignore,
    Reply(Vec<u8>),
    Event(Event),
    ReplyAndEvent(Vec<u8>, Event),
}
pub struct TerminalConfig {
    pub query_policy: QueryPolicy,
    pub da1_override: Option<&'static str>,
    pub extension: Option<Box<dyn OscExtension>>,
    pub xtversion: String,
}
impl Default for TerminalConfig {
    fn default() -> Self {
        Self {
            extension: None,
            query_policy: QueryPolicy::Reply,
            da1_override: None,
            xtversion: "vibe(1)".into(),
        }
    }
}
pub fn display_text(s: &str, limit: usize) -> String {
    let clean:String=s.chars().filter(|c|!matches!(*c,'\u{200b}'..='\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2060}'..='\u{2069}'|'\u{feff}')).collect();
    if clean.encode_utf16().count() <= limit {
        return clean;
    }
    if limit == 0 {
        return String::new();
    }
    let mut left = limit - 1;
    let mut out = String::new();
    for c in clean.chars() {
        if c.len_utf16() > left {
            break;
        }
        left -= c.len_utf16();
        out.push(c)
    }
    out.push('…');
    out
}

pub use grid::*;
use std::{
    collections::VecDeque,
    sync::Arc,
    time::{Duration, Instant},
};
use vte::{Params, Parser, Perform};
#[derive(Default, Clone, Debug)]
pub struct Modes {
    pub bracketed_paste: bool,
    pub focus_events: bool,
    pub application_cursor: bool,
    pub mouse: u16,
    pub sgr_mouse: bool,
    pub win32_input_mode: bool,
    pub cursor_shape: u16,
    pub cursor_hidden: bool,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    Bell,
    Osc52(Osc52Write),
    ShellMark(ShellMark),
    CustomOsc { code: u16, body: String },
}
#[derive(Debug, PartialEq, Eq)]
pub struct Notification {
    pub protocol: u16,
    pub title: String,
    pub body: String,
}
pub struct Terminal {
    pub(crate) output_seq: u64,
    pub(crate) last_output_at: Option<Instant>,
    parser: Parser,
    state: State,
}
struct State {
    config: TerminalConfig,
    line_count: u64,
    images: crate::term::images::Decoder,
    image_id: u64,
    grid: Grid,
    other: Grid,
    alt: bool,
    modes: Modes,
    title: String,
    events: VecDeque<Event>,
    live_events: VecDeque<(Instant, bool, Event)>,
    notifications: VecDeque<Notification>,
    reply: Vec<u8>,
    host: bool,
    replay: bool,
    link: Option<Arc<str>>,
    links: Vec<Arc<str>>,
    sync: Option<(Instant, usize)>,
    colors: [[u8; 3]; 2],
}
impl Terminal {
    pub fn new(cols: usize, rows: usize, scrollback: usize) -> Self {
        Self::configured(cols, rows, scrollback, Default::default())
    }
    pub fn configured(cols: usize, rows: usize, scrollback: usize, config: TerminalConfig) -> Self {
        let (w, h) = (cols.clamp(2, 4096), rows.clamp(1, 4096));
        Self {
            output_seq: 0,
            last_output_at: None,
            parser: Parser::new(),
            state: State {
                config,
                line_count: 0,
                images: Default::default(),
                image_id: 0,
                grid: Grid::new(w, h, scrollback),
                other: Grid::new(w, h, 0),
                alt: false,
                modes: Modes::default(),
                title: String::new(),
                events: VecDeque::new(),
                live_events: VecDeque::new(),
                notifications: VecDeque::new(),
                reply: Vec::new(),
                host: false,
                replay: false,
                link: None,
                links: Vec::new(),
                sync: None,
                colors: crate::term::theme::Theme::terminal_colors(false),
            },
        }
    }
    pub fn image(&self) -> Option<(u16, i32, u32, u32)> {
        let g = self.grid();
        let (y, x) = g
            .history
            .iter()
            .chain(&g.rows)
            .enumerate()
            .find_map(|(i, row)| {
                let (id, x) = row.image?;
                (id == self.state.image_id).then_some((i as i32 - g.history.len() as i32, x))
            })?;
        let (w, h) = self.state.images.latest()?.dimensions();
        Some((x, y, w, h))
    }
    pub fn open_image(&self, x: u16, y: i32) -> std::io::Result<()> {
        if self.image().map(|(x, y, _, _)| (x, y)) != Some((x, y)) {
            return Err(std::io::ErrorKind::NotFound.into());
        }
        let mut child = self
            .state
            .images
            .latest()
            .ok_or(std::io::ErrorKind::NotFound)?
            .open()?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }
    pub fn grid(&self) -> &Grid {
        &self.state.grid
    }
    pub fn modes(&self) -> &Modes {
        &self.state.modes
    }
    pub fn title(&self) -> &str {
        &self.state.title
    }
    pub fn alternate(&self) -> bool {
        self.state.alt
    }
    pub fn host_events(&mut self) -> impl Iterator<Item = (Instant, bool, Event)> + '_ {
        self.state.live_events.drain(..)
    }
    pub fn feed_host(&mut self, bytes: &[u8]) -> Vec<u8> {
        self.state.host = true;
        let reply = self.feed(bytes);
        self.state.host = false;
        reply
    }
    pub fn events(&mut self) -> impl Iterator<Item = Event> + '_ {
        self.state.events.drain(..)
    }
    pub fn take_notifications(&mut self) -> VecDeque<Notification> {
        std::mem::take(&mut self.state.notifications)
    }
    pub fn set_light_theme(&mut self, light: bool) {
        let [fg, bg] = crate::term::theme::Theme::terminal_colors(light);
        self.colors(fg, bg);
    }
    pub fn colors(&mut self, fg: [u8; 3], bg: [u8; 3]) {
        self.state.colors = [fg, bg]
    }
    pub fn resize(&mut self, cols: usize, rows: usize, conpty: bool) {
        let (w, h) = (cols.clamp(2, 4096), rows.clamp(1, 4096));
        self.state.grid.resize(w, h, !conpty && !self.state.alt);
        self.state.other.resize(w, h, !conpty && self.state.alt)
    }
    pub fn synchronized(&self, now: Instant) -> bool {
        self.state.sync.is_some_and(|(t, n)| {
            now.saturating_duration_since(t) < Duration::from_millis(150) && n < 2097152
        })
    }
    pub fn line_count(&self) -> u64 {
        self.state.line_count
    }
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<u8> {
        if !bytes.is_empty() && !self.state.replay {
            self.output_seq = self.output_seq.saturating_add(1);
            self.last_output_at = Some(Instant::now());
        }
        for chunk in bytes.chunks(4096) {
            self.parser.advance(&mut self.state, chunk);
            if let Some((_, n)) = &mut self.state.sync {
                *n += chunk.len();
                if !self.synchronized(Instant::now()) {
                    self.state.sync = None
                }
            }
        }
        if self.state.config.query_policy == QueryPolicy::Silent {
            self.state.reply.clear();
        }
        std::mem::take(&mut self.state.reply)
    }
    pub fn replay(&mut self, bytes: &[u8]) {
        self.state.replay = true;
        self.feed(bytes);
        self.state.replay = false
    }
}
impl State {
    fn send(&mut self, s: &str) {
        if !self.replay {
            self.reply.extend_from_slice(s.as_bytes())
        }
    }
    fn emit(&mut self, e: Event) {
        if !self.replay {
            if self.host && matches!(e, Event::Osc52(_) | Event::ShellMark(_)) {
                if self.live_events.len() >= 32 {
                    self.live_events.pop_front();
                }
                self.live_events.push_back((Instant::now(), self.alt, e));
                return;
            }
            if self.events.len() == 256 {
                self.events.pop_front();
            }
            self.events.push_back(e)
        }
    }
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
    fn hyperlink(&mut self, url: &str) {
        self.link = None;
        if url.len() > 2048
            || url.chars().any(|c| c.is_control() || c.is_whitespace())
            || !["https://", "http://", "file://", "mailto:"]
                .iter()
                .any(|p| url.starts_with(p))
        {
            return;
        }
        if let Some(link) = self.links.iter().find(|l| l.as_ref() == url) {
            self.link = Some(link.clone());
            return;
        }
        if self.links.len() >= 1024 {
            self.links.retain(|l| Arc::strong_count(l) > 1)
        }
        if self.links.len() < 1024 {
            let link: Arc<str> = url.into();
            self.links.push(link.clone());
            self.link = Some(link)
        }
    }
}
impl Perform for State {
    fn print(&mut self, c: char) {
        if !c.is_control() {
            self.grid.put(c, self.link.clone())
        }
    }
    fn execute(&mut self, b: u8) {
        let g = &mut self.grid;
        match b {
            7 => self.emit(Event::Bell),
            8 => g.x = g.x.saturating_sub(1),
            9 => g.x = ((g.x / 8 + 1) * 8).min(g.cols - 1),
            10..=12 => {
                self.line_count = self.line_count.saturating_add(1);
                g.newline()
            }
            13 => g.x = 0,
            _ => (),
        }
    }
    fn esc_dispatch(&mut self, _: &[u8], _: bool, b: u8) {
        let g = &mut self.grid;
        match b {
            b'7' => g.save(),
            b'8' => g.restore(),
            b'D' => g.newline(),
            b'M' if g.y == g.top => g.scroll(true),
            b'M' => g.y = g.y.saturating_sub(1),
            b'E' => {
                g.x = 0;
                g.newline()
            }
            _ => (),
        }
    }
    fn osc_dispatch(&mut self, p: &[&[u8]], bell: bool) {
        let raw = p.join(&b';');
        let Ok(s) = std::str::from_utf8(&raw) else {
            return;
        };
        let Some((code, body)) = s.split_once(';') else {
            return;
        };
        if matches!(code, "9" | "777" | "99") {
            if !self.replay
                && let Some(n) = Notification::parse(code, body)
            {
                if self.notifications.len() == 64 {
                    self.notifications.pop_front();
                }
                self.notifications.push_back(n);
            }
            return;
        }
        if code == "52" {
            if !self.replay
                && let Ok(write) = osc52::parse(body)
            {
                self.emit(Event::Osc52(write));
            }
            return;
        }
        if body.chars().any(char::is_control) {
            return;
        }
        if code == "1337"
            && !self.replay
            && body.starts_with("File=")
            && let Some((_, data)) = body.split_once(':')
        {
            self.images.push(data.as_bytes());
            if let Ok(Some(_)) = self.images.finish_png() {
                self.image_id = self.image_id.wrapping_add(1);
                self.grid.rows[self.grid.y].image = Some((self.image_id, self.grid.x as u16));
            }
            return;
        }
        match code {
            "0" | "2" => self.title = display_text(body, 512),
            "8" => self.hyperlink(body.split_once(';').map_or("", |x| x.1)),
            "133" => {
                if let Some(mark) = osc133::parse(body) {
                    self.emit(Event::ShellMark(mark))
                }
            }
            "10" | "11" if body == "?" => {
                let [r, g, b] = self.colors[usize::from(code == "11")].map(|x| u16::from(x) * 257);
                let end = if bell { "\x07" } else { "\x1b\\" };
                self.send(&format!("\x1b]{code};rgb:{r:04x}/{g:04x}/{b:04x}{end}"))
            }
            _ => {
                if !self.replay
                    && let Ok(code) = code.parse()
                    && let Some(ext) = self.config.extension.as_mut()
                {
                    match ext.handle(code, body, bell) {
                        OscAction::Ignore => (),
                        OscAction::Reply(bytes) => self.reply.extend(bytes),
                        OscAction::Event(event) => self.emit(event),
                        OscAction::ReplyAndEvent(bytes, event) => {
                            self.reply.extend(bytes);
                            self.emit(event)
                        }
                    }
                }
            }
        }
    }
    fn csi_dispatch(&mut self, p: &Params, i: &[u8], ignore: bool, c: char) {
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
            (b">", 'q') if n == 0 => self.send(&format!("\x1bP>|{}\x1b\\", self.config.xtversion)),
            (b"", 'c') if n == 0 => self.send(self.config.da1_override.unwrap_or("\x1b[?1;2c")),
            (b"?", 'u') => {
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

pub mod input;
pub mod pace;
#[cfg(test)]
mod tests;

impl Notification {
    fn parse(code: &str, data: &str) -> Option<Self> {
        let (protocol, title, body) = match code {
            "9" => (9, "", data),
            "777" => {
                let (title, body) = data.strip_prefix("notify;")?.split_once(';')?;
                (777, title, body)
            }
            "99" => (99, "", data.split_once(';')?.1),
            _ => return None,
        };
        let clean = |text: &str, limit: usize| {
            let mut out = String::new();
            for ch in text.chars().filter(|c| !c.is_control() && !matches!(*c,'\u{200b}'..='\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2060}'..='\u{2069}'|'\u{feff}')) {
                if out.len() + ch.len_utf8() > limit {
                    break;
                }
                out.push(ch);
            }
            out
        };
        let title = clean(title, 256);
        let body = clean(body, 512 - title.len());
        (!title.is_empty() || !body.is_empty()).then_some(Self {
            protocol,
            title,
            body,
        })
    }
}

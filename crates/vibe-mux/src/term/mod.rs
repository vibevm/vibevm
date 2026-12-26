#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A12-term-emulator#grid");
mod csi;
mod frame;
mod grid;
mod host;
pub mod images;
mod osc;
pub mod osc133;
pub mod osc52;
mod passthrough;
mod reflow;
pub use passthrough::AllowPassthrough;

/// Pixel dimensions describe the whole text area; zero means unknown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TermSize {
    pub cols: u16,
    pub rows: u16,
    pub xpixel: u16,
    pub ypixel: u16,
}
impl TermSize {
    pub const fn cells(cols: u16, rows: u16) -> Self {
        Self {
            cols,
            rows,
            xpixel: 0,
            ypixel: 0,
        }
    }
}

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
    pub allow_passthrough: AllowPassthrough,
    pub query_policy: QueryPolicy,
    pub da1_override: Option<&'static str>,
    pub extension: Option<Box<dyn OscExtension>>,
    pub xtversion: String,
}
impl Default for TerminalConfig {
    fn default() -> Self {
        Self {
            extension: None,
            allow_passthrough: AllowPassthrough::Off,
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
    passthrough: passthrough::Decoder,
    state: State,
}
struct State {
    config: TerminalConfig,
    pixels: (u16, u16),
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
    accept_clipboard: bool,
    host: bool,
    query_suffix: u8,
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
            passthrough: Default::default(),
            state: State {
                config,
                pixels: (0, 0),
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
                accept_clipboard: true,
                host: false,
                query_suffix: 0,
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
    pub fn configure_mux(&mut self, limit: usize, accept_clipboard: bool) {
        self.state.accept_clipboard = accept_clipboard;
        let grid = if self.state.alt {
            &mut self.state.other
        } else {
            &mut self.state.grid
        };
        grid.limit = limit;
        let remove = grid.history.len().saturating_sub(limit);
        grid.history.drain(..remove);
    }
    pub fn set_allow_passthrough(&mut self, mode: AllowPassthrough) {
        self.state.config.allow_passthrough = mode;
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
        self.resize_size(
            TermSize::cells(cols.min(4096) as u16, rows.min(4096) as u16),
            conpty,
        )
    }
    pub fn resize_size(&mut self, size: TermSize, conpty: bool) {
        let w = usize::from(size.cols.clamp(2, 4096));
        let h = usize::from(size.rows.clamp(1, 4096));
        self.state.pixels = (size.xpixel, size.ypixel);
        if (w, h) == (self.state.grid.cols, self.state.grid.rows.len()) {
            return;
        }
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
            let decoded = self
                .passthrough
                .decode(chunk, self.state.config.allow_passthrough);
            for part in decoded.chunks(4096) {
                self.advance_chunk(part);
            }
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
        if !self.accept_clipboard && matches!(e, Event::Osc52(_)) {
            return;
        }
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
        self.osc(p, bell)
    }
    fn csi_dispatch(&mut self, p: &Params, i: &[u8], ignore: bool, c: char) {
        self.csi(p, i, ignore, c)
    }
}

pub mod input;
pub mod pace;
#[cfg(test)]
mod tests;

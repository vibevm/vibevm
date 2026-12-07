use crate::display::safe_text;
use std::{
    io::{self, Write},
    time::{Duration, Instant},
};
pub(super) struct Screen {
    enabled: bool,
    #[cfg(feature = "tui")]
    raw: bool,
    lines: usize,
    last: Instant,
}
impl Screen {
    pub(super) fn new(enabled: bool) -> Self {
        let mut s = Self {
            enabled: enabled && cfg!(feature = "tui"),
            #[cfg(feature = "tui")]
            raw: false,
            lines: 0,
            last: Instant::now(),
        };
        if s.enabled {
            #[cfg(feature = "tui")]
            {
                use std::io::IsTerminal;
                if io::stdin().is_terminal() {
                    s.raw = ratatui_crossterm::crossterm::terminal::enable_raw_mode().is_ok();
                }
            }
            s.paint(&["Reading Git worktree inventory…".into()]);
        }
        s
    }
    pub(super) fn cancelled(&self) -> bool {
        #[cfg(feature = "tui")]
        {
            use ratatui_crossterm::crossterm::event::{self, Event, KeyCode, KeyModifiers};
            if self.raw
                && event::poll(Duration::ZERO).unwrap_or(false)
                && let Ok(Event::Key(k)) = event::read()
            {
                return k.code == KeyCode::Esc
                    || k.code == KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL);
            }
        }
        false
    }
    pub(super) fn due(&self) -> bool {
        self.enabled && self.last.elapsed() >= Duration::from_millis(100)
    }
    pub(super) fn redraw(&mut self, rows: &[String], footer: String) {
        if !self.enabled || self.last.elapsed() < Duration::from_millis(100) {
            return;
        }
        let (_, height) = self.size();
        let mut lines = rows
            .iter()
            .take(height.saturating_sub(3))
            .cloned()
            .collect::<Vec<_>>();
        lines.push(footer);
        self.paint(&lines);
    }
    fn size(&self) -> (usize, usize) {
        #[cfg(feature = "tui")]
        if let Ok((w, h)) = ratatui_crossterm::crossterm::terminal::size() {
            return (usize::from(w), usize::from(h));
        }
        (80, 24)
    }
    fn paint(&mut self, lines: &[String]) {
        let (width, _) = self.size();
        let mut out = io::stderr().lock();
        if self.lines > 0 {
            let _ = write!(out, "\x1b[{}A", self.lines);
        }
        for text in lines {
            let text = safe_text(text);
            #[cfg(feature = "tui")]
            let text = console::truncate_str(&text, width.saturating_sub(1), "…");
            #[cfg(not(feature = "tui"))]
            let _ = width;
            let _ = write!(out, "\r\x1b[2K{text}\r\n");
        }
        self.lines = lines.len();
        self.last = Instant::now();
        let _ = out.flush();
    }
}
impl Drop for Screen {
    fn drop(&mut self) {
        if self.enabled {
            let mut out = io::stderr().lock();
            if self.lines > 0 {
                let _ = write!(out, "\x1b[{}A\r\x1b[J", self.lines);
            }
            let _ = out.flush();
        }
        #[cfg(feature = "tui")]
        if self.raw {
            let _ = ratatui_crossterm::crossterm::terminal::disable_raw_mode();
        }
    }
}

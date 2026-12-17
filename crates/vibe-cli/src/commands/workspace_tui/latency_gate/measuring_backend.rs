#![deny(unsafe_code)]

use super::super::{WorkspaceApp, event_loop, shell};
use rat_salsa::Control;
use ratatui_core::{
    backend::{Backend, ClearType, WindowSize},
    buffer::Cell,
    layout::{Position, Size},
    terminal::Terminal,
};
use ratatui_crossterm::{CrosstermBackend, crossterm::event::Event};
use std::{
    cell::RefCell,
    io::{self, Write},
    rc::Rc,
    time::{Duration, Instant},
};

#[derive(Default)]
struct CountingState {
    bytes_written: usize,
    flushes: usize,
    sync_begin_count: usize,
    sync_end_count: usize,
    prefix: usize,
    end_before_begin: bool,
}

#[derive(Clone, Default)]
pub(super) struct CountingWriter(Rc<RefCell<CountingState>>);

impl CountingWriter {
    fn reset_counters(&self) {
        *self.0.borrow_mut() = CountingState::default();
    }
}

impl Write for CountingWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        const SYNC: &[u8] = b"\x1b[?2026";
        let mut s = self.0.borrow_mut();
        s.bytes_written += buf.len();
        // A control sequence can straddle two or more writes.
        for &byte in buf {
            if SYNC.get(s.prefix) == Some(&byte) {
                s.prefix += 1;
                continue;
            }
            if s.prefix == SYNC.len() {
                if byte == b'h' {
                    s.sync_begin_count += 1;
                }
                if byte == b'l' {
                    s.sync_end_count += 1;
                    s.end_before_begin |= s.sync_begin_count == 0;
                }
            }
            s.prefix = usize::from(byte == SYNC[0]);
        }
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        self.0.borrow_mut().flushes += 1;
        Ok(())
    }
}

pub(super) struct MeasuringBackend<W: Write> {
    inner: CrosstermBackend<W>,
    dirty_cells: usize,
    counters: CountingWriter,
}

impl MeasuringBackend<CountingWriter> {
    pub(super) fn new(counters: CountingWriter) -> Self {
        Self {
            inner: CrosstermBackend::new(counters.clone()),
            dirty_cells: 0,
            counters,
        }
    }
}

impl<W: Write> Write for MeasuringBackend<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.inner.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        Write::flush(&mut self.inner)
    }
}

impl<W: Write> Backend for MeasuringBackend<W> {
    type Error = io::Error;
    fn draw<'a, I>(&mut self, content: I) -> io::Result<()>
    where
        I: Iterator<Item = (u16, u16, &'a Cell)>,
    {
        self.inner.draw(content.inspect(|_| self.dirty_cells += 1))
    }
    fn append_lines(&mut self, n: u16) -> io::Result<()> {
        self.inner.append_lines(n)
    }
    fn hide_cursor(&mut self) -> io::Result<()> {
        self.inner.hide_cursor()
    }
    fn show_cursor(&mut self) -> io::Result<()> {
        self.inner.show_cursor()
    }
    fn get_cursor_position(&mut self) -> io::Result<Position> {
        self.inner.get_cursor_position()
    }
    fn set_cursor_position<P: Into<Position>>(&mut self, pos: P) -> io::Result<()> {
        self.inner.set_cursor_position(pos)
    }
    fn clear(&mut self) -> io::Result<()> {
        self.inner.clear()
    }
    fn clear_region(&mut self, kind: ClearType) -> io::Result<()> {
        self.inner.clear_region(kind)
    }
    fn size(&self) -> io::Result<Size> {
        self.inner.size()
    }
    fn window_size(&mut self) -> io::Result<WindowSize> {
        self.inner.window_size()
    }
    fn flush(&mut self) -> io::Result<()> {
        Backend::flush(&mut self.inner)
    }
}

pub(super) type MeasuredTerminal = Terminal<MeasuringBackend<CountingWriter>>;

pub(super) struct FrameMetrics {
    pub dirty_cells: usize,
    pub ansi_bytes: usize,
    pub flushes: usize,
    pub sync_balanced: bool,
    pub elapsed: Duration,
}

pub(super) fn measure_frame(
    terminal: &mut MeasuredTerminal,
    app: &mut WorkspaceApp,
) -> FrameMetrics {
    measure_draw(terminal, |area, buf| shell::draw(area, buf, app))
}

pub(super) fn measure_draw<
    F: FnOnce(ratatui_core::layout::Rect, &mut ratatui_core::buffer::Buffer),
>(
    terminal: &mut MeasuredTerminal,
    draw: F,
) -> FrameMetrics {
    let backend = terminal.backend_mut();
    backend.counters.reset_counters();
    backend.dirty_cells = 0;
    let start = Instant::now();
    backend.write_all(b"\x1b[?2026h").unwrap();
    terminal.draw(|f| draw(f.area(), f.buffer_mut())).unwrap();
    terminal.backend_mut().write_all(b"\x1b[?2026l").unwrap();
    Write::flush(terminal.backend_mut()).unwrap();
    let elapsed = start.elapsed();
    let backend = terminal.backend();
    let state = backend.counters.0.borrow();
    FrameMetrics {
        dirty_cells: backend.dirty_cells,
        ansi_bytes: state.bytes_written,
        flushes: state.flushes,
        sync_balanced: state.sync_begin_count == 1
            && state.sync_end_count == 1
            && !state.end_before_begin,
        elapsed,
    }
}

pub(super) struct EventFrameMetrics {
    pub rendered: bool,
    pub frame: FrameMetrics,
}

impl std::ops::Deref for EventFrameMetrics {
    type Target = FrameMetrics;
    fn deref(&self) -> &FrameMetrics {
        &self.frame
    }
}

pub(super) fn measure_event_and_frame(
    terminal: &mut MeasuredTerminal,
    event: &Event,
    app: &mut WorkspaceApp,
) -> EventFrameMetrics {
    measure_batch(terminal, std::slice::from_ref(event), app)
}

pub(super) fn measure_batch(
    terminal: &mut MeasuredTerminal,
    events: &[Event],
    app: &mut WorkspaceApp,
) -> EventFrameMetrics {
    let start = Instant::now();
    let mut rendered = false;
    for event in events {
        let control = event_loop::dispatch_terminal_event(event, app).unwrap();
        rendered |= matches!(control, Control::Changed);
    }
    let mut frame = if rendered {
        measure_frame(terminal, app)
    } else {
        FrameMetrics {
            dirty_cells: 0,
            ansi_bytes: 0,
            flushes: 0,
            sync_balanced: true,
            elapsed: Duration::ZERO,
        }
    };
    frame.elapsed = start.elapsed();
    EventFrameMetrics { rendered, frame }
}

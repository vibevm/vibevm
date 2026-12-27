#![deny(unsafe_code)]
//! One terminal lifetime per foreground handoff.
use super::{AppEvent, NavIntent, Screen, WorkspaceApp, shell};
use anyhow::Result;
use rat_salsa::Control;
use ratatui_core::terminal::Terminal;
#[cfg(not(windows))]
use ratatui_crossterm::crossterm::event::{
    KeyboardEnhancementFlags as Flags, PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
};
use ratatui_crossterm::{
    CrosstermBackend,
    crossterm::{
        ExecutableCommand,
        cursor::{DisableBlinking, EnableBlinking, SetCursorStyle, Show},
        event::{
            self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste,
            EnableMouseCapture, Event, MouseEventKind,
        },
        terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
    },
};
use std::{
    collections::VecDeque,
    io::{self, BufWriter, Write},
    time::{Duration, Instant},
};

struct TerminalGuard<W: Write> {
    out: W,
    alt_screen: bool,
    mouse: bool,
    paste: bool,
    blinking: bool,
    #[cfg(not(windows))]
    kitty_flags: bool,
    raw_mode: bool,
}

impl<W: Write> TerminalGuard<W> {
    fn enter(out: W) -> io::Result<Self> {
        let mut guard = Self {
            out,
            alt_screen: false,
            mouse: false,
            paste: false,
            blinking: false,
            #[cfg(not(windows))]
            kitty_flags: false,
            raw_mode: false,
        };
        guard.out.execute(EnterAlternateScreen)?;
        guard.alt_screen = true;
        guard.out.execute(EnableMouseCapture)?;
        guard.mouse = true;
        guard.out.execute(EnableBracketedPaste)?;
        guard.paste = true;
        guard.out.execute(event::EnableFocusChange)?;
        guard.out.execute(EnableBlinking)?;
        guard.blinking = true;
        guard.out.execute(SetCursorStyle::DefaultUserShape)?;
        #[cfg(not(windows))]
        {
            guard.kitty_flags = guard
                .out
                .execute(PushKeyboardEnhancementFlags(
                    Flags::REPORT_EVENT_TYPES
                        | Flags::DISAMBIGUATE_ESCAPE_CODES
                        | Flags::REPORT_ALTERNATE_KEYS
                        | Flags::REPORT_ALL_KEYS_AS_ESCAPE_CODES,
                ))
                .is_ok();
        }
        enable_raw_mode()?;
        guard.raw_mode = true;
        Ok(guard)
    }
}

impl<W: Write> Drop for TerminalGuard<W> {
    fn drop(&mut self) {
        let _ = self.out.write_all(b"\x1b[?2026l");
        let _ = self.out.execute(Show);
        if self.raw_mode {
            let _ = disable_raw_mode();
        }
        #[cfg(not(windows))]
        if self.kitty_flags {
            let _ = self.out.execute(PopKeyboardEnhancementFlags);
        }
        let _ = self.out.execute(SetCursorStyle::DefaultUserShape);
        if self.blinking {
            let _ = self.out.execute(DisableBlinking);
        }
        if self.paste {
            let _ = self.out.execute(event::DisableFocusChange);
            let _ = self.out.execute(DisableBracketedPaste);
        }
        if self.mouse {
            let _ = self.out.execute(DisableMouseCapture);
        }
        if self.alt_screen {
            let _ = self.out.execute(LeaveAlternateScreen);
        }
        let _ = self.out.flush();
    }
}

pub(super) fn run_session(app: &mut WorkspaceApp) -> Result<()> {
    let _guard = TerminalGuard::enter(io::stdout())?;
    {
        let writer = BufWriter::with_capacity(64 * 1024, io::stdout());
        let mut terminal = Terminal::new(CrosstermBackend::new(writer))?;
        let Some(mut host) = super::agents_host::Host::start(&mut terminal, app)? else {
            return Ok(());
        };
        let result = run_loop(&mut terminal, app, &mut host);
        host.detach();
        let flushed = Write::flush(terminal.backend_mut());
        drop(terminal);
        result?;
        flushed?;
        drop(_guard);
        host.summary();
    }
    Ok(())
}

pub(super) fn draw_framed_csi2026<W: Write>(
    terminal: &mut Terminal<CrosstermBackend<W>>,
    app: &mut WorkspaceApp,
) -> io::Result<()> {
    let begin = Write::write_all(terminal.backend_mut(), b"\x1b[?2026h");
    let draw = if begin.is_ok() {
        terminal
            .draw(|frame| {
                let area = frame.area();
                shell::draw(area, frame.buffer_mut(), app);
            })
            .map(|_| ())
    } else {
        Ok(())
    };
    let draw = draw.and_then(|_| {
        if let Some(title) = app.view_prefs.title(app.roster.badges(), app.lang) {
            write!(terminal.backend_mut(), "\x1b]2;{title}\x1b\\")?;
        }
        Ok(())
    });
    let end = Write::write_all(terminal.backend_mut(), b"\x1b[?2026l");
    let flushed = Write::flush(terminal.backend_mut());
    begin.and(draw).and(end).and(flushed)
}

fn run_loop<W: Write>(
    terminal: &mut Terminal<CrosstermBackend<W>>,
    app: &mut WorkspaceApp,
    host: &mut super::agents_host::Host,
) -> Result<()> {
    host.refresh(app);
    draw_framed_csi2026(terminal, app)?;
    let tick_interval = Duration::from_millis(100);
    let mut next_tick = Instant::now() + tick_interval;
    loop {
        let mut dirty = host.drain(app);
        let mut wait = next_tick.saturating_duration_since(Instant::now());
        if app.blame.pending() || app.has_pending_syntax() {
            wait = wait.min(Duration::from_millis(4));
        }
        if let Some(deadline) = app.zen_deadline() {
            wait = wait.min(deadline.saturating_duration_since(Instant::now()));
        }
        if event::poll(wait)? {
            let mut batch = vec![event::read()?];
            while batch.len() < 64 && event::poll(Duration::ZERO)? {
                batch.push(event::read()?);
            }
            let queue = coalesce_batch(batch)
                .into_iter()
                .map(AppEvent::from)
                .collect();
            if process_batch(queue, &mut dirty, |ev, redraw| {
                if redraw {
                    draw_framed_csi2026(terminal, app)?;
                }
                dispatch_terminal_event(ev, app)
            })? {
                return Ok(());
            }
        }
        dirty |= host.drain(app);
        if host.quit {
            return Ok(());
        }
        dirty |= app.poll_syntax();
        let now = Instant::now();
        dirty |= app.expire_zen_hint(now);
        if now >= next_tick {
            next_tick = now + tick_interval;
            dirty |= poll_tick(app);
            dirty |= host.refresh(app);
        }
        if dirty {
            draw_framed_csi2026(terminal, app)?;
        }
    }
}

// Return true on Quit. Forwarded events take precedence over unread batch input.
fn process_batch(
    mut queue: VecDeque<AppEvent>,
    dirty: &mut bool,
    mut dispatch: impl FnMut(&Event, bool) -> Result<Control<AppEvent>>,
) -> Result<bool> {
    while let Some(AppEvent::Terminal(event)) = queue.pop_front() {
        let redraw = matches!(event, Event::Mouse(_)) && std::mem::take(dirty);
        match dispatch(&event, redraw)? {
            Control::Quit => return Ok(true),
            Control::Changed => *dirty = true,
            Control::Continue | Control::Unchanged => {}
            Control::Event(next) => queue.push_front(next),
            _ => {}
        }
    }
    Ok(false)
}

pub(super) fn coalesce_batch(events: Vec<Event>) -> Vec<Event> {
    let mut out = Vec::with_capacity(events.len());
    for event in events {
        let replace = match (out.last(), &event) {
            (Some(Event::Resize(..)), Event::Resize(..)) => true,
            (Some(Event::Mouse(a)), Event::Mouse(b)) => {
                a.kind == MouseEventKind::Moved && b.kind == MouseEventKind::Moved
            }
            _ => false,
        };
        if replace {
            out.pop();
        }
        out.push(event);
    }
    out
}

pub(super) fn dispatch_terminal_event(
    event: &Event,
    app: &mut WorkspaceApp,
) -> Result<Control<AppEvent>> {
    let action = shell::handle(event, app)?;
    if !matches!(event, Event::Mouse(_)) && matches!(action, Control::Changed) {
        app.mouse.invalidate();
    }
    Ok(action)
}

pub(super) fn poll_tick(app: &mut WorkspaceApp) -> bool {
    let changed = match app.active {
        Screen::Log => {
            let polled = app.log.poll();
            if app.log.take_open_commit() {
                let target = app.root.clone();
                app.navigate(Screen::Commit, NavIntent::OpenCommit(target));
                true
            } else {
                polled
            }
        }
        Screen::Worktrees => app.worktrees.poll(),
        Screen::Commit => app.commit.poll(),
        Screen::Branches => {
            let polled = app.branches.poll();
            if polled {
                app.refresh_header_coords();
            }
            polled
        }
        Screen::Repos => app.repos.poll(),
        Screen::Network => app.tg.poll(),
        _ => false,
    };
    let expired = app.flash.as_ref().is_some_and(|t| t.is_expired());
    if expired {
        app.flash = None;
    }
    let changed = app.probe_tick()
        | shell::sync_workspace_cache(app)
        | app.poll_cache()
        | app.poll_composer()
        | expired
        | changed;
    let navigation = app.poll_navigation(changed);
    if app.poll_jobs() || changed || navigation {
        app.mouse.hits.clear();
        true
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::tree::tui::ui::hit_map::HitTarget;
    use event::{KeyCode, KeyModifiers, MouseButton, MouseEvent};
    use ratatui_core::{
        layout::Rect,
        terminal::{TerminalOptions, Viewport},
    };

    fn mouse(kind: MouseEventKind) -> Event {
        Event::Mouse(MouseEvent {
            kind,
            column: 3,
            row: 1,
            modifiers: KeyModifiers::NONE,
        })
    }

    #[test]
    fn forwarded_input_precedes_batch_and_quit_stops_it() {
        let queue = [Event::FocusLost, Event::FocusGained, Event::Resize(1, 1)]
            .map(AppEvent::from)
            .into();
        let mut seen = Vec::new();
        let mut dirty = false;
        let quit = process_batch(queue, &mut dirty, |ev, redraw| {
            seen.push((ev.clone(), redraw));
            Ok(match ev {
                Event::FocusLost => Control::Event(Event::Paste("first".into()).into()),
                Event::Paste(_) => Control::Changed,
                Event::FocusGained => Control::Quit,
                _ => panic!("dispatched after quit"),
            })
        })
        .unwrap();
        assert!(quit && dirty);
        assert_eq!(
            seen,
            [
                (Event::FocusLost, false),
                (Event::Paste("first".into()), false),
                (Event::FocusGained, false)
            ]
        );
    }

    #[test]
    fn pending_change_redraws_before_hover_and_click() {
        let queue = [
            Event::Resize(10, 10),
            Event::FocusLost,
            mouse(MouseEventKind::Moved),
            mouse(MouseEventKind::Down(MouseButton::Left)),
        ]
        .map(AppEvent::from)
        .into();
        let mut dirty = false;
        process_batch(queue, &mut dirty, |ev, redraw| {
            assert_eq!(redraw, matches!(ev, Event::Mouse(_)));
            Ok(match ev {
                Event::FocusLost => Control::Unchanged,
                Event::Mouse(m) if m.kind != MouseEventKind::Moved => Control::Continue,
                _ => Control::Changed,
            })
        })
        .unwrap();
        assert!(!dirty);
    }

    #[derive(Default)]
    struct Capture {
        bytes: Vec<u8>,
        fail_at: Option<usize>,
        flushed: bool,
    }
    impl Write for Capture {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.flushed = false;
            if self.fail_at == Some(self.bytes.len()) {
                self.fail_at = None;
                return Err(io::Error::other("injected write failure"));
            }
            self.bytes.extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            self.flushed = true;
            Ok(())
        }
    }

    #[test]
    fn frame_resets_and_flushes_even_when_begin_or_draw_fails() {
        let root = tempfile::tempdir().unwrap();
        let mut app = WorkspaceApp::new(Screen::Files, None, root.path().into(), None, true);
        for offset in [0, b"\x1b[?2026h".len()] {
            let mut capture = Capture {
                fail_at: Some(offset),
                ..Capture::default()
            };
            let mut terminal = Terminal::with_options(
                CrosstermBackend::new(&mut capture),
                TerminalOptions {
                    viewport: Viewport::Fixed(Rect::new(0, 0, 80, 24)),
                },
            )
            .unwrap();
            let err = draw_framed_csi2026(&mut terminal, &mut app).unwrap_err();
            drop(terminal);
            assert_eq!(err.to_string(), "injected write failure");
            assert!(capture.flushed && capture.bytes.ends_with(b"\x1b[?2026l"));
        }
    }

    #[cfg(not(windows))]
    #[test]
    fn partial_setup_restores_only_enabled_modes() {
        let mut prefix = Vec::new();
        prefix
            .execute(EnterAlternateScreen)
            .unwrap()
            .execute(EnableMouseCapture)
            .unwrap();
        let mut capture = Capture {
            fail_at: Some(prefix.len()),
            ..Capture::default()
        };
        assert!(TerminalGuard::enter(&mut capture).is_err());
        prefix.extend_from_slice(b"\x1b[?2026l");
        prefix
            .execute(Show)
            .unwrap()
            .execute(SetCursorStyle::DefaultUserShape)
            .unwrap()
            .execute(DisableMouseCapture)
            .unwrap()
            .execute(LeaveAlternateScreen)
            .unwrap();
        assert_eq!(capture.bytes, prefix);
        assert!(capture.flushed);
    }

    #[cfg(not(windows))]
    #[test]
    fn unwind_leaves_alt_screen_even_if_reset_fails() {
        let mut capture = Capture {
            fail_at: Some(0),
            ..Capture::default()
        };
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = TerminalGuard {
                out: &mut capture,
                alt_screen: true,
                mouse: true,
                paste: true,
                blinking: true,
                kitty_flags: true,
                raw_mode: false,
            };
            panic!("session failed");
        }));
        assert!(result.is_err());
        let mut expected = Vec::new();
        expected
            .execute(Show)
            .unwrap()
            .execute(PopKeyboardEnhancementFlags)
            .unwrap()
            .execute(SetCursorStyle::DefaultUserShape)
            .unwrap()
            .execute(DisableBlinking)
            .unwrap()
            .execute(event::DisableFocusChange)
            .unwrap()
            .execute(DisableBracketedPaste)
            .unwrap()
            .execute(DisableMouseCapture)
            .unwrap()
            .execute(LeaveAlternateScreen)
            .unwrap();
        assert_eq!(capture.bytes, expected);
        assert!(capture.flushed);
    }

    fn tab_app(root: &std::path::Path) -> WorkspaceApp {
        let mut app = WorkspaceApp::new(Screen::Network, None, root.into(), None, true);
        app.mouse.hits.push(
            Rect::new(0, 1, 8, 1),
            HitTarget::Key(KeyCode::Char(Screen::Repos.digit()), KeyModifiers::NONE),
        );
        app
    }
    #[test]
    fn inert_wheel_keeps_tab_clickable() {
        let root = tempfile::tempdir().unwrap();
        let mut app = tab_app(root.path());
        assert!(matches!(
            dispatch_terminal_event(&mouse(MouseEventKind::ScrollDown), &mut app).unwrap(),
            Control::Continue
        ));
        let _ = dispatch_terminal_event(&mouse(MouseEventKind::Down(MouseButton::Left)), &mut app)
            .unwrap();
        assert_eq!(app.active, Screen::Repos);
        assert!(app.mouse.hits.hit(3, 1).is_none());
    }
    #[test]
    fn only_hover_transition_requests_redraw() {
        let root = tempfile::tempdir().unwrap();
        let mut app = tab_app(root.path());
        let moved = mouse(MouseEventKind::Moved);
        assert!(matches!(
            dispatch_terminal_event(&moved, &mut app).unwrap(),
            Control::Changed
        ));
        assert!(matches!(
            dispatch_terminal_event(&moved, &mut app).unwrap(),
            Control::Continue
        ));
        assert!(app.mouse.hovered.is_some());
    }
}

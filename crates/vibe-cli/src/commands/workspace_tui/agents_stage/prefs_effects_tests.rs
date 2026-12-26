#![deny(unsafe_code)]
use super::super::agents_host::Preferences;
use super::*;
use ratatui_core::{buffer::Buffer, style::Color};
use ratatui_crossterm::crossterm::event::{
    MouseEvent,
    MouseEventKind::{self, *},
};
use vibe_agents::sets::HostQualifiedId;

use super::super::prefs_effects_tests::World;
use crate::commands::tree::tui::snapshot::terminal_ink;
use vibe_agents::term::Color as Ink;
fn configured(w: &World) -> Stage {
    let global = vibe_core::settings::settings_dir().unwrap();
    let mut st = Stage::default();
    Preferences::open_stage(&mut st, &w.0, false, Some(&global), &w.0).unwrap();
    st.settings.normalize();
    st.layout.area = Rect::new(0, 0, 100, 30);
    st.layout.rail = false;
    st
}
fn pane(w: &World, bytes: &[u8]) -> (Stage, Id) {
    let mut st = configured(w);
    let id = Id::Agent(HostQualifiedId {
        host: "local".into(),
        id: "one".into(),
    });
    let mut t = Terminal::new(32, 4, st.settings.history_capacity());
    t.feed(bytes);
    st.sessions.insert(
        id.clone(),
        Session {
            hosted: true,
            terminal: Some(Arc::new(Mutex::new(t))),
            ..Default::default()
        },
    );
    st.order.push(id.clone());
    st.layout.place(1, id.clone());
    (st, id)
}
fn frame(w: &World, bytes: &[u8], light: bool, focused: bool) -> Buffer {
    let (mut st, id) = pane(w, bytes);
    let s = st.sessions.get_mut(&id).unwrap();
    s.display.configure_terminal(
        &st.settings,
        light,
        crate::commands::tree::tui::theme::Tier::T3,
        Some((0, 2, 16, 9)),
    );
    let r = Rect::new(0, 0, 32, 4);
    let mut b = Buffer::empty(r);
    s.display.draw(
        &s.terminal.as_ref().unwrap().lock().unwrap(),
        &mut b,
        r,
        &st.settings.appearance,
        focused,
        false,
        false,
    );
    b
}
fn fg(w: &World, light: bool) -> Color {
    frame(w, b"x", light, true)[(0, 0)].fg
}
fn click(s: &mut Stage, kind: MouseEventKind, x: u16, modifiers: M) {
    assert!(s.mouse(MouseEvent {
        kind,
        column: x,
        row: 1,
        modifiers
    }));
}
const LINES: &[u8] = b"a\r\nb\r\nc\r\nd\r\ne\r\nf\r\ng\r\nh\r\ni\r\nj";

#[test]
fn palette_slots() {
    World::run(|w| {
        w.set("terminal.distinct_light_theme", true);
        let dark = ["light", "dark"].map(|name| {
            w.set("terminal.theme_dark", name);
            fg(&w, false)
        });
        // SET-TERMINAL-THEME-DARK
        assert_ne!(dark[0], dark[1]);
        let light = ["dark", "light"].map(|name| {
            w.set("terminal.theme_light", name);
            fg(&w, true)
        });
        // SET-TERMINAL-THEME-LIGHT
        assert_ne!(light[0], light[1]);
        for distinct in [false, true] {
            w.set("terminal.distinct_light_theme", distinct);
            // SET-TERMINAL-DISTINCT-LIGHT-THEME
            assert_eq!(fg(&w, true), light[usize::from(distinct)]);
        }
    });
}
#[test]
fn wcag_palette() {
    World::run(|w| {
        let set_gray = |hex: &str| {
            w.set(
                "terminal.color_overrides",
                format!(r##"{{dark={{foreground="#{hex}",background="#{hex}"}}}}"##),
            )
        };
        let gray = || {
            let Color::Rgb(r, g, b) = fg(&w, false) else {
                panic!("expected truecolor")
            };
            assert_eq!((r, g), (g, b));
            r
        };
        // First passing sRGB grays on black (3 and 7) and white (4.5).
        set_gray("000000");
        assert_eq!(gray(), 90);
        set_gray("ffffff");
        assert_eq!(gray(), 118);
        set_gray("000000");
        w.set("terminal.color_contrast", "7.0");
        assert_eq!(gray(), 149);
        w.set("terminal.color_contrast", "1.0");
        assert_eq!(gray(), 0);
    });
}
#[test]
fn palette_colors() {
    World::run(|w| {
        let colors = ["21.0", "1.0"].map(|ratio| {
            w.set("terminal.color_contrast", ratio);
            fg(&w, false)
        });
        // SET-TERMINAL-COLOR-CONTRAST
        assert_ne!(colors[0], colors[1]);
        w.set("terminal.theme_dark", "mine");
        for n in [3, 4] {
            w.set(
                "terminal.custom_themes",
                format!(r##"[{{name="mine",foreground="#0000{n:02x}"}}]"##),
            );
            // SET-TERMINAL-CUSTOM-THEMES
            assert_eq!(fg(&w, false), terminal_ink(Ink::Rgb(0, 0, n), false));
        }
        for n in [1, 2] {
            w.set(
                "terminal.color_overrides",
                format!(r##"{{dark={{foreground="#{n:02x}0000"}}}}"##),
            );
            // SET-TERMINAL-COLOR-OVERRIDES
            assert_eq!(fg(&w, false), terminal_ink(Ink::Rgb(n, 0, 0), false));
        }
    });
}
#[test]
fn images_and_launch_overlay() {
    World::run(|w| {
        w.set("terminal.theme_dark", "dark");
        for on in [false, true] {
            w.set("terminal.inline_images", on);
            // SET-TERMINAL-INLINE-IMAGES
            assert_eq!(frame(&w, b"", false, true)[(0, 2)].symbol() != " ", on);
            w.set("terminal.claude_code_theme_sync", on);
            // SET-TERMINAL-CLAUDE-CODE-THEME-SYNC
            assert_eq!(
                configured(&w).settings.claude_theme_overlay(false),
                on.then(|| serde_json::json!({"theme":"dark"}))
            );
        }
    });
}
#[test]
fn fractional_fast_wheel() {
    World::run(|w| {
        for (speed, offsets) in [("1.5", [1, 3]), ("2.5", [2, 5])] {
            w.set("terminal.scroll_speed_fast", speed);
            let (mut s, id) = pane(&w, LINES);
            for offset in offsets {
                click(&mut s, ScrollUp, 1, M::SHIFT);
                // SET-TERMINAL-SCROLL-SPEED-FAST
                assert_eq!(s.sessions[&id].display.scroll, offset);
            }
        }
    });
}

#[test]
fn scrollback_limit() {
    use crate::{
        cli::{AgentModeArg, PrefsArgs, PrefsSetArgs, PrefsSubcommand},
        commands::prefs,
        output,
    };
    World::run(|w| {
        w.set("scrollback", 100_000);
        let ctx = output::Context::from_flags(true, false, None, false, AgentModeArg::Auto);
        let args = PrefsSetArgs {
            key: "agents.scrollback".into(),
            value: "100001".into(),
            layer: None,
            path: w.0.clone(),
        };
        let result = prefs::run(
            &ctx,
            PrefsArgs {
                command: Some(PrefsSubcommand::Set(args)),
            },
            true,
        );
        // SET-TERMINAL-SCROLLBACK-ROWS
        assert!(result.is_err());
        let mut settings = configured(&w).settings;
        assert_eq!(settings.history_capacity(), 100_000);
        settings.scrollback += 1;
        settings.normalize();
        assert_eq!(settings.history_capacity(), 100_000);
    });
}

#[test]
fn scrolling() {
    World::run(|w| {
        for on in [true, false] {
            w.set("terminal.scroll_on_user_input", on);
            let (mut s, id) = pane(&w, LINES);
            click(&mut s, ScrollUp, 1, M::NONE);
            assert!(s.sessions[&id].display.scroll > 0);
            s.write(&id, vec![vec![65]]);
            // SET-TERMINAL-SCROLL-ON-USER-INPUT
            assert_eq!(s.sessions[&id].display.scroll == 0, on);
        }
        for n in [2, 4] {
            w.set("terminal.scroll_speed_fast", n);
            let (mut s, id) = pane(&w, LINES);
            click(&mut s, ScrollUp, 1, M::SHIFT);
            // SET-TERMINAL-SCROLL-SPEED-FAST
            assert_eq!(s.sessions[&id].display.scroll, n);
        }
        for n in [1, 3] {
            w.set("terminal.scroll_speed_tui", n);
            let (mut s, _) = pane(&w, b"\x1b[?1000h\x1b[?1006h");
            s.agent = true;
            click(&mut s, ScrollUp, 1, M::NONE);
            let Some(Request::Write(_, bytes)) = s.requests.pop_front() else {
                panic!("missing wheel input")
            };
            // SET-TERMINAL-SCROLL-SPEED-TUI
            assert_eq!(bytes.len(), n);
        }
    });
}
#[test]
fn background_limits() {
    use std::time::{Duration, Instant};
    World::run(|w| {
        for n in [100, 150] {
            w.set("terminal.background_scrollback_limit", n);
            let (mut s, id) = pane(&w, &LINES.repeat(30));
            s.trim_background(&[]);
            // SET-TERMINAL-BACKGROUND-SCROLLBACK-LIMIT
            assert_eq!(
                s.sessions[&id]
                    .terminal
                    .as_ref()
                    .unwrap()
                    .lock()
                    .unwrap()
                    .grid()
                    .history
                    .len(),
                n
            );
        }
        for mode in ["off", "default"] {
            w.set("terminal.background_idle_suspend", mode);
            let (mut s, id) = pane(&w, LINES);
            let start = Instant::now();
            s.trim_at(&[], start);
            s.trim_at(&[], start + Duration::from_secs(60));
            // SET-TERMINAL-BACKGROUND-IDLE-SUSPEND
            assert_eq!(s.sessions[&id].terminal.is_none(), mode == "default");
        }
    });
}

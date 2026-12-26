#![deny(unsafe_code)]
use super::super::agents_host::{Preferences, effects};
use super::*;
use crate::commands::workspace_tui::prefs_effects_tests::World;
use ratatui_core::{
    buffer::Buffer,
    style::{Color, Modifier},
};
use ratatui_crossterm::crossterm::event::{
    MouseButton::*,
    MouseEvent,
    MouseEventKind::{self, *},
};
use vibe_agents::sets::HostQualifiedId;

fn configured(w: &World, body: &str) -> Stage {
    for line in body.lines() {
        let (key, value) = line.split_once('=').unwrap();
        w.set(key, value);
    }
    let global = vibe_core::settings::settings_dir().unwrap();
    let mut st = Stage::default();
    Preferences::open_stage(&mut st, &w.0, false, Some(&global), &w.0.join("state")).unwrap();
    st.settings.normalize();
    st.layout.area = Rect::new(0, 0, 100, 30);
    st.layout.rail = false;
    st
}
fn pane(w: &World, body: &str, bytes: &[u8]) -> (Stage, Id) {
    let mut st = configured(w, body);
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
fn frame(w: &World, body: &str, bytes: &[u8], light: bool, focused: bool) -> Buffer {
    let (mut st, id) = pane(w, body, bytes);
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
fn fg(w: &World, body: &str, light: bool) -> Color {
    frame(w, body, b"x", light, true)[(0, 0)].fg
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
fn wheel(w: &World, body: &str, m: M) -> usize {
    let (mut s, id) = pane(w, body, LINES);
    click(&mut s, ScrollUp, 1, m);
    s.sessions[&id].display.scroll
}
fn launch(w: &World, body: &str, windows: bool) -> serde_json::Value {
    effects::shell(
        &configured(w, body).settings,
        "test",
        std::path::Path::new("."),
        windows,
        || false,
    )
}
#[test]
// effect-witness: SET-TERMINAL-DEFAULT-SHELL
fn default_shell() {
    World::run(|w| {
        for name in ["bash", "fish", "my-shell", "/usr/local/bin/my-shell"] {
            assert_eq!(
                launch(&w, &format!("shell='{name}'"), false)["provider"],
                name
            )
        }
    });
}
#[test]
// effect-witness: SET-TERMINAL-DEFAULT-SHELL-ARGS
fn shell_args() {
    World::run(|w| {
        assert_eq!(
            launch(&w, "shell_args=[]", false)["args"],
            serde_json::json!([])
        );
        assert_eq!(
            launch(&w, "shell_args=['-c','two words','']", false)["args"],
            serde_json::json!(["-c", "two words", ""])
        );
    });
}
#[test]
// effect-witness: SET-TERMINAL-WINDOWS-SHELL
fn windows_shell() {
    World::run(|w| {
        for name in ["cmd", "bash", "wsl"] {
            assert_eq!(
                launch(&w, &format!("terminal.windows_shell='{name}.exe'"), true)["provider"],
                format!("{name}.exe")
            )
        }
    });
}
#[test]
// effect-witness: SET-TERMINAL-WINDOWS-POWERSHELL-VERSION
fn powershell() {
    World::run(|w| {
        for exe in ["powershell.exe", "pwsh.exe"] {
            assert_eq!(
                launch(
                    &w,
                    &format!("terminal.windows_powershell_version='{exe}'"),
                    true
                )["provider"],
                exe
            )
        }
    });
}
#[test]
// effect-witness: SET-TERMINAL-MAX-RUNNING-TERMINALS
fn admission() {
    World::run(|w| {
        for n in [1, 2] {
            let mut st = configured(&w, &format!("terminalLimit={n}"));
            st.settings.effective = Some(vibe_agents::daemon::admission::Limit {
                count: 256,
                source: "settings",
                editable: true,
            });
            st.used = 1;
            st.action("agents.shell.new", None);
            assert_eq!(
                matches!(st.requests.front(), Some(Request::Shell(..))),
                n == 2
            );
        }
    });
}
#[test]
// effect-witness: SET-TERMINAL-BOLD-BRIGHT-COLORS
fn bold() {
    World::run(|w| {
        let red =
            |on| frame(&w, &format!("boldBright={on}"), b"\x1b[1;31mx", false, true)[(0, 0)].fg;
        assert_ne!(red(false), red(true));
    });
}
#[test]
// effect-witness: SET-TERMINAL-CURSOR-BLINK
fn blink() {
    World::run(|w| {
        for on in [false, true] {
            assert_eq!(
                frame(&w, &format!("cursorBlink={on}"), b"", false, true)[(0, 0)]
                    .modifier
                    .contains(Modifier::SLOW_BLINK),
                on
            )
        }
    });
}
#[test]
// effect-witness: SET-TERMINAL-CURSOR-SHAPE
fn shape() {
    World::run(|w| {
        for (shape, symbol) in [("block", " "), ("bar", "▏")] {
            assert_eq!(
                frame(&w, &format!("cursorStyle='{shape}'"), b"", false, true)[(0, 0)].symbol(),
                symbol
            )
        }
    });
}
#[test]
// effect-witness: SET-TERMINAL-INACTIVE-PANE-OPACITY
fn inactive() {
    World::run(|w| {
        for opacity in ["0.0", "0.20", "0.9", "1.0"] {
            assert_eq!(
                frame(&w, &format!("inactiveDim={opacity}"), b"x", false, false)[(0, 0)]
                    .modifier
                    .contains(Modifier::DIM),
                opacity != "1.0"
            )
        }
    });
}
#[test]
// effect-witness: SET-TERMINAL-COLOR-CONTRAST
fn contrast() {
    World::run(|w| {
        assert_ne!(
            fg(&w, "terminal.color_contrast=1.0", false),
            fg(&w, "terminal.color_contrast=21.0", false)
        );
    });
}
#[test]
// effect-witness: SET-TERMINAL-COLOR-OVERRIDES
fn overrides() {
    World::run(|w| {
        for n in [1, 2] {
            assert_eq!(
                fg(
                    &w,
                    &format!(
                        "terminal.color_contrast=1.0\nterminal.color_overrides={{dark={{foreground='#{n:02x}0000'}}}}"
                    ),
                    false
                ),
                terminal_ink(Ink::Rgb(n, 0, 0), false)
            )
        }
    });
}
#[test]
// effect-witness: SET-TERMINAL-CUSTOM-THEMES
fn custom() {
    World::run(|w| {
        for n in [3, 4] {
            assert_eq!(
                fg(
                    &w,
                    &format!(
                        "terminal.color_contrast=1.0\nterminal.theme_dark='mine'\nterminal.custom_themes=[{{name='mine',foreground='#0000{n:02x}'}}]"
                    ),
                    false
                ),
                terminal_ink(Ink::Rgb(0, 0, n), false)
            )
        }
    });
}
#[test]
// effect-witness: SET-TERMINAL-THEME-DARK
fn dark() {
    World::run(|w| {
        assert_ne!(
            fg(&w, "terminal.theme_dark='dark'", false),
            fg(&w, "terminal.theme_dark='light'", false)
        )
    });
}
#[test]
// effect-witness: SET-TERMINAL-THEME-LIGHT
fn light() {
    World::run(|w| {
        let color = |name: &str| {
            fg(
                &w,
                &format!("terminal.distinct_light_theme=true\nterminal.theme_light='{name}'"),
                true,
            )
        };
        assert_ne!(color("light"), color("dark"));
    });
}
#[test]
// effect-witness: SET-TERMINAL-DISTINCT-LIGHT-THEME
fn distinct() {
    World::run(|w| {
        let color = |on| {
            fg(
                &w,
                &format!(
                    "terminal.distinct_light_theme={on}\nterminal.theme_dark='dark'\nterminal.theme_light='light'"
                ),
                true,
            )
        };
        assert_ne!(color(false), color(true));
    });
}
#[test]
// effect-witness: SET-TERMINAL-INLINE-IMAGES
fn images() {
    World::run(|w| {
        for on in [false, true] {
            assert_eq!(
                frame(
                    &w,
                    &format!("terminal.inline_images={on}"),
                    b"",
                    false,
                    true
                )[(0, 2)]
                    .symbol()
                    != " ",
                on
            )
        }
    });
}
#[test]
// effect-witness: SET-TERMINAL-FOCUS-FOLLOWS-MOUSE
fn focus() {
    World::run(|w| {
        for on in [false, true] {
            let (mut s, _) = pane(&w, &format!("focusFollowsMouse={on}"), b"");
            s.layout.preset(Preset::Pair(None));
            s.layout.focus(2);
            click(&mut s, Moved, 1, M::NONE);
            assert_eq!(s.layout.view.focus == 1, on);
        }
    });
}
#[test]
// effect-witness: SET-TERMINAL-RIGHT-CLICK-TO-PASTE
fn right_click() {
    World::run(|w| {
        for on in [false, true] {
            let (mut s, _) = pane(&w, &format!("rightClickPaste={on}"), b"");
            click(&mut s, Down(Right), 1, M::NONE);
            assert_eq!(s.dialog.is_none(), on);
            if on {
                assert!(s.status.contains("Enter"))
            }
        }
    });
}
#[test]
// effect-witness: SET-TERMINAL-COPY-ON-SELECT
fn copy_selection() {
    World::run(|w| {
        for on in [false, true] {
            let (mut s, _) = pane(&w, &format!("copyOnSelect={on}"), b"hello");
            click(&mut s, Down(Left), 0, M::NONE);
            click(&mut s, Up(Left), 4, M::NONE);
            assert_eq!(s.clipboard.as_deref(), on.then_some("hello"));
        }
    });
}
#[test]
// effect-witness: SET-TERMINAL-TRIM-COPY-INDENT
fn trim() {
    World::run(|w| {
        for on in [false, true] {
            let (mut s, id) = pane(&w, &format!("trimGutter={on}"), b"  hello");
            s.sessions.get_mut(&id).unwrap().display.selection =
                Some(copy::Selection((0, 0), (0, 6)));
            s.action("pane.copy.screen", None);
            assert_eq!(s.clipboard.unwrap(), if on { "hello" } else { "  hello" });
        }
    });
}
#[test]
// effect-witness: SET-TERMINAL-WORD-SEPARATORS
fn words() {
    World::run(|w| {
        for (sep, text) in [("-", "hi"), (",", "hi-all")] {
            let (mut s, _) = pane(&w, &format!("wordSeparators='{sep}'"), b"hi-all");
            for _ in 0..2 {
                click(&mut s, Down(Left), 1, M::NONE);
                click(&mut s, Up(Left), 1, M::NONE);
            }
            assert_eq!(s.last_selection, text);
        }
    });
}
#[test]
// effect-witness: SET-TERMINAL-SCROLL-ON-USER-INPUT
fn scroll_input() {
    World::run(|w| {
        for on in [false, true] {
            let (mut s, id) = pane(&w, &format!("terminal.scroll_on_user_input={on}"), LINES);
            click(&mut s, ScrollUp, 1, M::NONE);
            s.write(&id, vec![vec![65]]);
            assert_eq!(s.sessions[&id].display.scroll == 0, on);
        }
    });
}
#[test]
// effect-witness: SET-TERMINAL-SCROLL-SPEED-NORMAL
fn normal() {
    World::run(|w| {
        for n in [1, 3] {
            assert_eq!(wheel(&w, &format!("scrollSpeed={n}"), M::NONE), n)
        }
    });
}
#[test]
// effect-witness: SET-TERMINAL-SCROLL-SPEED-FAST
fn fast() {
    World::run(|w| {
        let (mut s, id) = pane(&w, "terminal.scroll_speed_fast=1.5", LINES);
        for _ in 0..2 {
            click(&mut s, ScrollUp, 1, M::SHIFT);
        }
        assert_eq!(s.sessions[&id].display.scroll, 3);
        for n in [2, 4] {
            assert_eq!(
                wheel(&w, &format!("terminal.scroll_speed_fast={n}"), M::SHIFT),
                n
            )
        }
    });
}
#[test]
// effect-witness: SET-TERMINAL-SCROLL-SPEED-TUI
fn tui() {
    World::run(|w| {
        for n in [1, 3] {
            let (mut s, _) = pane(
                &w,
                &format!("terminal.scroll_speed_tui={n}"),
                b"\x1b[?1000h\x1b[?1006h",
            );
            s.agent = true;
            click(&mut s, ScrollUp, 1, M::NONE);
            let Some(Request::Write(_, bytes)) = s.requests.pop_front() else {
                panic!("missing wheel input")
            };
            assert_eq!(bytes.len(), n);
        }
    });
}
#[test]
// effect-witness: SET-TERMINAL-SCROLLBACK-ROWS
fn rows() {
    World::run(|w| {
        let mut settings = settings::Settings::default();
        assert_eq!(settings.scrollback, 10000);
        for (n, result) in [(0, 1), (100001, 100000)] {
            settings.scrollback = n;
            settings.normalize();
            assert_eq!(settings.scrollback, result);
        }
        for n in [1, 3] {
            let (s, id) = pane(&w, &format!("scrollback={n}"), LINES);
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
    });
}
#[test]
// effect-witness: SET-TERMINAL-BACKGROUND-SCROLLBACK-LIMIT
fn background() {
    World::run(|w| {
        for n in [100, 150] {
            let (mut s, id) = pane(
                &w,
                &format!("terminal.background_scrollback_limit={n}"),
                &LINES.repeat(30),
            );
            s.trim_background(&[]);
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
    });
}
#[test]
// effect-witness: SET-TERMINAL-BACKGROUND-IDLE-SUSPEND
fn suspend() {
    World::run(|w| {
        use std::time::{Duration, Instant};
        for (value, ms) in [
            ("0", 0),
            ("false", 0),
            ("off", 0),
            ("default", 60000),
            ("10", 10),
            ("2147483647", 2147483647),
        ] {
            let (mut s, id) = pane(
                &w,
                &format!("terminal.background_idle_suspend=\"{value}\""),
                LINES,
            );
            let start = Instant::now();
            s.trim_at(&[], start);
            s.trim_at(
                &[],
                start + Duration::from_millis(if ms == 0 { 70000 } else { ms - 1 }),
            );
            assert!(s.sessions[&id].terminal.is_some());
            s.trim_at(&[], start + Duration::from_millis(ms));
            assert_eq!(s.sessions[&id].terminal.is_none(), ms != 0);
        }
    });
}

#[test]
// effect-witness: SET-TERMINAL-OSC52-CLIPBOARD-WRITE
fn osc52() {
    World::run(|w| {
        let reply = serde_json::json!({"text":"copy me"});
        for (policy, expected) in [("allow", Some("copy me")), ("deny", None)] {
            let s = configured(&w, &format!("osc52_policy=\"{policy}\""));
            assert_eq!(s.settings.clipboard_payload(&reply), expected);
        }
    });
}
#[test]
// effect-witness: SET-TERMINAL-CLAUDE-CODE-THEME-SYNC
fn query_theme() {
    World::run(|w| {
        let response = |sync| {
            let s = configured(
                &w,
                &format!(
                    "terminal.distinct_light_theme=false\nterminal.theme_dark=\"dark\"\nterminal.claude_code_theme_sync={sync}"
                ),
            );
            let mut t = Terminal::new(4, 2, 0);
            t.set_light_theme(s.settings.query_light(Some(Tier1Agent::Claude), true));
            t.feed(b"\x1b]11;?\x07")
        };
        assert_eq!(response(false), b"\x1b]11;rgb:1010/1818/2020\x07");
        assert_eq!(response(true), response(false));
        assert!(
            configured(&w, "terminal.claude_code_theme_sync=false")
                .settings
                .claude_theme_overlay(true)
                .is_none()
        );
        w.set("terminal.distinct_light_theme", true);
        let s = configured(&w, "terminal.claude_code_theme_sync=true");
        for (light, name) in [(true, "light"), (false, "dark")] {
            assert_eq!(
                s.settings.claude_theme_overlay(light),
                Some(serde_json::json!({"theme":name}))
            );
        }
    });
}

use crate::commands::tree::tui::snapshot::terminal_ink;
use vibe_agents::term::Color as Ink;

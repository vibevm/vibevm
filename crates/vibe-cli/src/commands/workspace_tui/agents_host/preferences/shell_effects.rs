#![deny(unsafe_code)]
use super::*;
use crate::commands::workspace_tui::agents_stage::{Session, Stage, hint_mode::Hit};
use crate::commands::workspace_tui::prefs_effects_tests::World;
use vibe_agents::sets::{HostQualifiedId, SetMember};
fn stage(w: &World) -> (Stage, SetMember) {
    let global = vibe_core::settings::settings_dir().unwrap();
    let mut st = Stage::default();
    Preferences::open_stage(&mut st, &w.0, false, Some(&global), &w.0.join("state")).unwrap();
    let id = SetMember::Agent(HostQualifiedId {
        host: "local".into(),
        id: "test".into(),
    });
    st.sessions.insert(
        id.clone(),
        Session {
            shell: true,
            hosted: true,
            running: Some("build".into()),
            ..Default::default()
        },
    );
    st.order.push(id.clone());
    st.layout.rail = false;
    (st, id)
}
#[test]
// witness: SET-GENERAL-CONFIRM-CLOSE-RUNNING
fn s9b_witnesses_close_running() {
    World::run(|w| {
        let close = |value| {
            w.set("closeGuard", value);
            let (mut st, id) = stage(&w);
            st.confirm(&id, false);
            (st.dialog.is_some(), st.requests.len())
        };
        assert_eq!(close(true), (true, 0));
        assert_eq!(close(false), (false, 1));
    });
}
#[test]
// effect-witness: SET-GENERAL-TRUSTED-UNC-SHARES
fn unc() {
    World::run(|w| {
        use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
        let asks = |host: &str| {
            w.set("links.unc_hosts", format!("['{host}']"));
            let (mut st, id) = stage(&w);
            st.link = Some(Hit {
                target: st.target(&id),
                raw: r"\\server\share\main.rs".into(),
                slot: 1,
                x: 0,
                y: 0,
                label: String::new(),
                picked: false,
            });
            assert!(st.key(
                KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
                &vibe_actions::Keymap::new(),
                Some(id)
            ));
            st.unc
        };
        assert!(asks("other"));
        assert!(!asks("server"));
    });
}

// witness: SET-BROWSER-TERMINAL-LINK-PLAIN-CLICK
#[test]
fn plain_link_click() {
    use crate::commands::workspace_tui::agents_stage::Request;
    use ratatui_core::{buffer::Buffer, layout::Rect};
    use ratatui_crossterm::crossterm::event::{
        KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
    };
    World::run(|w| {
        std::fs::write(w.0.join("sample.rs"), "fn main() {}\n").unwrap();
        for mode in ["actions", "open", "none"] {
            w.set("links.click_mode", mode);
            let (mut st, id) = stage(&w);
            st.layout.area = Rect::new(0, 0, 120, 32);
            st.place(id.clone(), 1, false);
            st.requests.clear();
            let (_, pane) = st.layout.geometry()[0];
            let session = st.sessions.get_mut(&id).unwrap();
            session.cwd = w.0.clone();
            session.root = w.0.clone();
            let mut term = vibe_agents::term::Terminal::new(40, 8, 1);
            term.feed(b"sample.rs:1:2");
            let body = Rect::new(pane.x, pane.y + 1, pane.width, pane.height - 1);
            let mut buf = Buffer::empty(body);
            session.display.draw(
                &term,
                &mut buf,
                body,
                &st.settings.appearance,
                true,
                false,
                false,
            );
            let text: String = buf.content.iter().map(|cell| cell.symbol()).collect();
            assert!(text.starts_with("sample.rs:1:2"), "{text}");
            session.terminal = Some(std::sync::Arc::new(std::sync::Mutex::new(term)));
            let handled = st.mouse(MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: body.x + 2,
                row: body.y,
                modifiers: KeyModifiers::NONE,
            });
            assert_eq!(handled, mode != "none", "{mode}");
            assert_eq!(st.link_popup, mode == "actions", "{mode}");
            if mode == "open" {
                assert!(matches!(st.requests.pop_back(), Some(Request::Navigate(_))));
            }
            assert!(st.requests.is_empty());
        }
    });
}

#[test]
// effect-witness: SET-GENERAL-TERMINAL-SHORTCUT-POLICY
fn mode_routing() {
    World::run(|w| {
        use crate::commands::workspace_tui::{
            actions_catalog::WorkspaceActionBundle, agents_stage::Request,
        };
        use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
        let (mut st, id) = stage(&w);
        let keys = WorkspaceActionBundle::build().keymap;
        st.sessions.get_mut(&id).unwrap().terminal = Some(std::sync::Arc::new(
            std::sync::Mutex::new(vibe_agents::term::Terminal::new(40, 8, 1)),
        ));
        st.place(id, 1, true);
        st.requests.clear();
        let ctrl = |ch| KeyEvent::new(KeyCode::Char(ch), KeyModifiers::CONTROL);
        st.key(ctrl('c'), &keys, None);
        assert!(matches!(st.requests.pop_front(),Some(Request::Write(_,v)) if v.concat()==[3]));
        st.key(ctrl(']'), &keys, None);
        assert!(!st.agent);
        st.key(ctrl('c'), &keys, None);
        assert!(!st.requests.iter().any(|r| matches!(r, Request::Write(..))));
    });
}

#[test]
// effect-witness: SET-TERMINAL-WINDOWS-CONPTY-LIBRARY
fn conpty_library() {
    use vibe_agents::launch_seam::terminal::TerminalPlan;
    World::run(|w| {
        let path = vibe_core::settings::settings_toml_path().unwrap();
        for dll in [r"C:\bin\conpty.dll", r"D:\tools\conpty.dll"] {
            w.set("terminal.windows_conpty_library", dll);
            let plan = TerminalPlan::read(&path, "windows").unwrap();
            assert_eq!(plan.conpty_library.as_deref(), Some(dll));
            assert!(
                TerminalPlan::read(&path, "linux")
                    .unwrap()
                    .conpty_library
                    .is_none()
            );
        }
    });
}

// witness: SET-EXPERIMENTAL-IDLE-AGENT-SLEEP
#[test]
fn s9b_witnesses_sleep() {
    World::run(|w| {
        w.set("workspaces.sleep_minutes", 2);
        for enabled in [true, false] {
            w.set("workspaces.sleep", enabled);
            let (st, _) = stage(&w);
            let due = super::super::effects::due;
            assert!(!due(&st.settings, 119_999));
            assert_eq!(due(&st.settings, 120_000), enabled);
        }
    });
}

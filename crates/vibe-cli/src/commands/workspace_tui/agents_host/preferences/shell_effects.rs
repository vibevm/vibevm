#![deny(unsafe_code)]
use super::*;
use crate::commands::workspace_tui::agents_stage::{Session, Stage, hint_mode::Hit};
use vibe_agents::sets::{HostQualifiedId, SetMember};
fn stage(text: &str) -> (Stage, SetMember) {
    let dir = tempfile::tempdir().unwrap();
    let global = dir.path();
    std::fs::write(global.join("settings.toml"), text).unwrap();
    let mut st = Stage::default();
    Preferences::open_stage(&mut st, &global.join("repo"), false, Some(global), global).unwrap();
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
// effect-witness: SET-GENERAL-CONFIRM-CLOSE-RUNNING
fn close_running() {
    let close = |value| {
        let (mut st, id) = stage(&format!("agents.closeGuard={value}"));
        st.confirm(&id, false);
        (st.dialog.is_some(), st.requests.len())
    };
    assert_eq!(close(true), (true, 0));
    assert_eq!(close(false), (false, 1));
}
#[test]
// effect-witness: SET-GENERAL-TRUSTED-UNC-SHARES
fn unc() {
    use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    let asks = |host: &str| {
        let (mut st, id) = stage(&format!("agents.links.unc_hosts=['{host}']"));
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
}

#[test]
// effect-witness: SET-GENERAL-TERMINAL-SHORTCUT-POLICY
fn mode_routing() {
    use crate::commands::workspace_tui::{
        actions_catalog::WorkspaceActionBundle, agents_stage::Request,
    };
    use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    let (mut st, id) = stage("");
    let keys = WorkspaceActionBundle::build().keymap;
    st.sessions.get_mut(&id).unwrap().terminal = Some(std::sync::Arc::new(std::sync::Mutex::new(
        vibe_agents::term::Terminal::new(40, 8, 1),
    )));
    st.place(id, 1, true);
    st.requests.clear();
    let ctrl = |ch| KeyEvent::new(KeyCode::Char(ch), KeyModifiers::CONTROL);
    st.key(ctrl('c'), &keys, None);
    assert!(matches!(st.requests.pop_front(),Some(Request::Write(_,v)) if v.concat()==[3]));
    st.key(ctrl(']'), &keys, None);
    assert!(!st.agent);
    st.key(ctrl('c'), &keys, None);
    assert!(!st.requests.iter().any(|r| matches!(r, Request::Write(..))));
}

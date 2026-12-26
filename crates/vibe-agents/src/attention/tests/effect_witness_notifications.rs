#![deny(unsafe_code)]
use super::*;
fn configured(text: &str) -> Router {
    let mut r = Router::default();
    let doc: toml::Table = toml::from_str(&format!("[agents.attention]\n{text}")).unwrap();
    r.apply_preferences(doc["agents"].as_table().unwrap());
    r
}
fn delivered(text: &str, state: AttentionState, outside_set: bool) -> bool {
    let d = configured(text).route(
        &row("a", state),
        Context {
            outside_set,
            ..Default::default()
        },
        false,
        1,
    );
    assert!(d.unread);
    d.phone.is_some()
}
#[test]
// effect-witness: SET-NOTIFICATIONS-ENABLED
fn enabled() {
    assert!(delivered("enabled=true", Asking, false));
    assert!(!delivered("enabled=false", Asking, false));
}
#[test]
// effect-witness: SET-NOTIFICATIONS-AGENT-NEEDS-INPUT
fn agent_needs_input() {
    assert!(delivered("notify=['asking']", Asking, false));
    assert!(!delivered("notify=['review']", Asking, false));
}
#[test]
// effect-witness: SET-NOTIFICATIONS-AGENT-TASK-COMPLETE
fn agent_task_complete() {
    assert!(delivered("notify=['review']", Review, false));
    assert!(!delivered("notify=['asking']", Review, false));
}
#[test]
// effect-witness: SET-NOTIFICATIONS-MUTED-SOURCES
fn muted_sources() {
    assert!(delivered("muted_hosts=['other']", Review, false));
    assert!(!delivered("muted_hosts=['h']", Review, false));
}
#[test]
// effect-witness: SET-NOTIFICATIONS-MUTED-WORKSPACES
fn muted_workspaces() {
    assert!(delivered("muted_workspaces=['other']", Review, false));
    assert!(!delivered("muted_workspaces=['w']", Review, false));
}
#[test]
// effect-witness: SET-NOTIFICATIONS-NOTIFY-HIDDEN-WORKSPACES
fn notify_hidden_workspaces() {
    assert!(delivered("call_outside_set='always'", Review, true));
    assert!(!delivered("call_outside_set='failures'", Review, true));
}
#[test]
// effect-witness: SET-NOTIFICATIONS-TERMINAL-BELL
fn terminal_bell() {
    let ring = |text| {
        let mut r = configured(text);
        let id = "a".into();
        let c = Context::default();
        assert!(r.terminal_bell(&id, c, 0));
        r.poll_bell(&id, "shell", c, false, false, 300)
    };
    assert_eq!(ring("notify=['shell-bell']").as_deref(), Some("shell"));
    assert_eq!(ring("notify=[]"), None);
}
#[test]
// effect-witness: SET-NOTIFICATIONS-DOCK-UNREAD-BADGE
fn title() {
    let b = BadgeSummary {
        waiting_count: 2,
        ..Default::default()
    };
    assert!(
        configured("window_title=true")
            .window_title(&b)
            .unwrap()
            .contains('2')
    );
    assert_eq!(configured("window_title=false").window_title(&b), None);
}
#[test]
// effect-witness: SET-NOTIFICATIONS-MUTE-WHILE-FOCUSED
fn focus() {
    let send = |focused| {
        configured("notify=['asking']").route(
            &row("a", Asking),
            Context {
                on_stage: true,
                focused,
                ..Default::default()
            },
            false,
            1,
        )
    };
    assert!(send(false).phone.is_some());
    assert_eq!(send(true).rejection, Some(Rejection::Focused));
}

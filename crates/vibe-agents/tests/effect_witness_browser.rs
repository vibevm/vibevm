#![deny(unsafe_code)]
use vibe_agents::browser::{
    Tabs,
    gate::{Agent, Caller, Class, Gate},
    session::Settings,
};
fn prefs(text: &str) -> serde_json::Value {
    serde_json::to_value(
        toml::from_str::<toml::Table>(&format!("[agents.browser]\n{text}")).unwrap(),
    )
    .unwrap()["agents"]
        .take()
}
#[test]
// effect-witness: SET-BROWSER-AGENT-BROWSER-USE
fn automation() {
    let mut gate = Gate::default();
    let a = Agent {
        name: "a".into(),
        tree: "tree".into(),
        turn: 1,
    };
    for flag in [true, false] {
        let mut policy = Settings::default();
        policy.apply_preferences(&prefs(&format!("agent_browser_use={flag}")));
        gate.enable(policy.agents_enabled);
        assert_eq!(
            gate.admit(
                Caller::Automation(&a),
                "tree",
                Class::Observe,
                "snapshot",
                None
            )
            .is_ok(),
            flag
        );
    }
}
#[test]
// effect-witness: SET-BROWSER-HOME-PAGE
fn home() {
    let mut tabs = Tabs::default();
    for host in ["example.org", "example.com"] {
        let id = tabs
            .home(&prefs(&format!("home_page='{host}'")))
            .unwrap()
            .unwrap();
        assert_eq!(tabs.page(id).unwrap().url(), format!("https://{host}"));
    }
}
#[test]
// effect-witness: SET-BROWSER-DEFAULT-SEARCH-ENGINE
fn typed() {
    let mut tabs = Tabs::default();
    tabs.open("about:blank", None, 0).unwrap();
    let tab = tabs.page(1).unwrap();
    for (engine, url) in [
        ("kagi", "https://kagi.com/search?q=%61"),
        ("google", "https://www.google.com/search?q=%61"),
        ("bing", "https://www.bing.com/search?q=%61"),
        ("duckduckgo", "https://duckduckgo.com/?q=%61"),
    ] {
        tab.navigate_with(
            "a",
            true,
            &prefs(&format!("default_search_engine='{engine}'")),
        )
        .unwrap();
        assert_eq!(tab.url(), url);
    }
}
#[test]
// effect-witness: SET-BROWSER-LOCALHOST-WORKTREE-LABELS
fn label() {
    let mut tabs = Tabs::default();
    tabs.open("localhost:8080", None, 0).unwrap();
    let tab = tabs.page(1).unwrap();
    let enabled = prefs("localhost_worktree_labels=true");
    assert_eq!(
        tab.loopback_route("tree", &enabled)
            .unwrap()
            .upstream
            .to_string(),
        "127.0.0.1:8080"
    );
    assert_eq!(
        tab.label("tree", &prefs("localhost_worktree_labels=false")),
        tab.url()
    );
    for flag in [false, true] {
        assert_eq!(
            tab.label(
                "project/tree",
                &prefs(&format!("localhost_worktree_labels={flag}"))
            )
            .starts_with("http://tree-2.vibe.localhost:8080"),
            flag
        );
    }
}

use vibe_agents::browser::snapshot::Capture;
fn check_file(file: Capture, dir: &std::path::Path) {
    assert!(file.path.starts_with(dir));
    assert_eq!(std::fs::read(&file.path).unwrap(), b"masked");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for (path, mode) in [
            (file.path.as_path(), 0o600),
            (file.path.parent().unwrap(), 0o700),
        ] {
            assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, mode);
        }
    }
    let path = file.path.clone();
    drop(file);
    assert!(!path.exists());
}
#[test]
// effect-witness: SET-BROWSER-SCREENSHOT-DIR
fn browser_export() {
    let state = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    for dir in [state.path(), other.path()] {
        let v = prefs(&format!("screenshot_dir='{}'", dir.display()));
        check_file(
            Capture::browser(&v, state.path(), b"masked", 0).unwrap(),
            dir,
        );
    }
}
#[test]
// effect-witness: SET-COMPUTER-USE-SCREENSHOT-DIR
fn desktop_export() {
    let state = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let mut policy = vibe_agents::desktop_auto::Policy::default();
    policy.interactive_enable(true);
    for dir in [state.path(), other.path()] {
        let v = prefs(&format!(
            "[agents.computer]\nuse_screenshot_dir='{}'",
            dir.display()
        ));
        check_file(policy.export(&v, state.path(), b"masked", 0).unwrap(), dir);
    }
}

#[test]
fn route_is_http_loopback_only() {
    let enabled = prefs("localhost_worktree_labels=true");
    let mut tabs = Tabs::default();
    tabs.open("http://[::1]:1234/path?q=1#test", None, 0)
        .unwrap();
    let tab = tabs.page(1).unwrap();
    let route = tab.loopback_route("project/Feature A", &enabled).unwrap();
    assert_eq!(
        route.url,
        "http://feature-a.vibe.localhost:1234/path?q=1#test"
    );
    assert_eq!(route.upstream.to_string(), "[::1]:1234");
    for url in [
        "http://localhost.example.org",
        "https://localhost:1234",
        "http://localhost@external.example",
    ] {
        tab.navigate_with(url, false, &enabled).unwrap();
        assert!(tab.loopback_route("tree", &enabled).is_none());
    }
}

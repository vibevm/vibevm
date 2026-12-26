#![deny(unsafe_code)]
use std::path::Path;

pub(in super::super) fn click_mode(
    path: Option<&Path>,
    middle: bool,
    modified: bool,
    plain: usize,
) -> usize {
    if modified {
        return 1;
    }
    let (group, key, fallback) = if middle {
        ("browser", "terminal_url_middle_click", 1)
    } else {
        ("links", "click_mode", plain)
    };
    let agents = path.and_then(vibe_agents::sessions::history::agents_at);
    match agents
        .as_ref()
        .and_then(|a| a.get(group)?.get(key)?.as_str())
    {
        Some("open") => 1,
        Some("actions") => 0,
        Some("none") => 2,
        _ => fallback,
    }
}

// SET-BROWSER-TERMINAL-LINK-PLAIN-CLICK / SET-BROWSER-TERMINAL-URL-MIDDLE-CLICK
#[test]
fn mouse_routes_keep_modified_open() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("settings.toml");
    for (plain, middle, left, mid) in [
        ("open", "actions", 1, 0),
        ("actions", "open", 0, 1),
        ("none", "none", 2, 2),
    ] {
        std::fs::write(&path,format!("agents.links.click_mode='{plain}'\nagents.browser.terminal_url_middle_click='{middle}'")).unwrap();
        assert_eq!(click_mode(Some(&path), false, false, 0), left);
        assert_eq!(click_mode(Some(&path), true, false, 0), mid);
        assert_eq!(click_mode(Some(&path), false, true, 0), 1);
    }
}

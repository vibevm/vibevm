#![deny(unsafe_code)]
use super::*;
use crate::commands::workspace_tui::prefs_effects_tests::World;

fn line(w: &World) -> String {
    let mut prefs = ViewPrefs::read(&w.resolved());
    prefs.1.windows.push(Usage {
        provider: "pi",
        window: Window {
            name: "5h".into(),
            remaining: 72,
            measured_ms: 1,
            fresh_until_ms: 100,
            reset_ms: None,
        },
    });
    prefs.line(2, 10, UiLang::En)
}
// witness: SET-APPEARANCE-STATUS-BAR-ITEMS
#[test]
fn items() {
    World::run(|w| {
        for (items, expected) in [("[\"pi\"]", "pi 28%"), ("[\"attention\"]", "Waiting 2")] {
            w.set("appearance.status_bar_items", items);
            assert_eq!(line(&w), expected);
        }
    })
}
// witness: SET-APPEARANCE-STATUS-BAR-USAGE-DISPLAY
#[test]
fn display() {
    World::run(|w| {
        for (mode, percent) in [("remaining", "72%"), ("used", "28%")] {
            w.set("appearance.status_bar_usage_display", mode);
            assert!(line(&w).ends_with(percent));
        }
    })
}
// witness: SET-APPEARANCE-STATUS-BAR-USAGE-FORMAT
#[test]
fn template() {
    World::run(|w| {
        for (format, suffix) in [
            ("{provider}={usage}", "pi=28%"),
            ("{provider}:{usage}", "pi:28%"),
        ] {
            w.set("appearance.status_bar_usage_format", format);
            assert!(line(&w).ends_with(suffix));
        }
    })
}

#[test]
fn pinned_groups() {
    use vibe_agents::{sets::*, *};
    World::run(|w| {
        let mut e = StatusEngine::default();
        e.register(
            PaneOwner {
                id: "a".into(),
                workspace: WorkspaceRef {
                    host: "local".into(),
                    worktree_id: "wt".into(),
                },
                provider: None,
                pid: None,
                session_id: None,
                launch_token: "a".into(),
                structured: false,
                local: true,
            },
            1,
        );
        let rows = e.snapshot().rows;
        let mut sets = SetStore::default();
        sets.add(PINNED, SetMember::agent(&rows[0])).unwrap();
        for keep in [false, true] {
            w.set("appearance.keep_pinned_in_groups", keep);
            ViewPrefs::read(&w.resolved()).group(&mut sets);
            let visible = sets.resolve_visible_groups(&View::All, &rows, |_| true);
            // SET-APPEARANCE-KEEP-PINNED-IN-GROUPS
            assert_eq!(visible.total, 1);
            assert_eq!(visible.groups.is_empty(), !keep);
        }
    });
}
#[test]
fn status_modes() {
    World::run(|w| {
        w.set("appearance.status_bar_items", r#"["pi"]"#);
        for show in [false, true] {
            w.set("appearance.status_bar_visible", show);
            // SET-APPEARANCE-STATUS-BAR-VISIBLE
            assert_eq!(line(&w).is_empty(), !show);
        }
        for (mode, expected) in [("compact", "pi 28%"), ("verbose", "pi 5h used 28%")] {
            w.set("appearance.status_bar_usage_mode", mode);
            // SET-APPEARANCE-STATUS-BAR-USAGE-MODE
            assert_eq!(line(&w), expected);
        }
    });
}

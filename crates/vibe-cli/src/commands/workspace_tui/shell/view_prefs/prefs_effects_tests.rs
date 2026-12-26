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

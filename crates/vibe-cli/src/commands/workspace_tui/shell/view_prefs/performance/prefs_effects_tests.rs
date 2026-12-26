#![deny(unsafe_code)]
use super::*;
use crate::commands::workspace_tui::prefs_effects_tests::World;

fn notice(key: &str, kind: Notice) {
    World::run(|w| {
        for enabled in [false, true] {
            w.set(key, enabled);
            let prefs = Monitor::new(&w.resolved());
            let result = evaluate(
                &prefs.settings,
                || matches!(kind, Notice::Disk).then_some((0, 100)),
                || if matches!(kind, Notice::Tabs) { 10 } else { 0 },
                || {
                    if matches!(kind, Notice::History) {
                        5 * GIB
                    } else {
                        0
                    }
                },
            );
            assert_eq!(result, enabled.then_some(kind));
        }
    })
}
// witness: SET-NOTIFICATIONS-PERF-DISK-ALMOST-FULL
#[test]
fn disk() {
    notice("perf_notices.disk_almost_full", Notice::Disk)
}
// witness: SET-NOTIFICATIONS-PERF-HIDDEN-BROWSER-TABS
#[test]
fn tabs() {
    notice("perf_notices.hidden_browser_tabs", Notice::Tabs)
}
// witness: SET-NOTIFICATIONS-PERF-LARGE-CHAT-HISTORY
#[test]
fn history() {
    notice("perf_notices.large_chat_history", Notice::History)
}

#![deny(unsafe_code)]
use super::*;
use crate::commands::workspace_tui::prefs_effects_tests::World;

// witness: SET-SESSION-HISTORY-SEARCH-ENABLED
#[test]
fn search_index() {
    World::run(|w| {
        let mut view = ViewState::default();
        let snapshot = vibe_agents::StatusEngine::default().snapshot();
        for enabled in [true, false] {
            w.set("session_history.search_enabled", enabled);
            view.refresh(&snapshot, &w.0);
            assert_eq!(w.0.join("history.sqlite").is_file(), enabled);
        }
    })
}

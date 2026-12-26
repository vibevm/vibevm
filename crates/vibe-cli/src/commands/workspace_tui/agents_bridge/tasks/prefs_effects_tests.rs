#![deny(unsafe_code)]
use super::*;
use crate::commands::workspace_tui::prefs_effects_tests::World;

fn filter(key: &str, values: [&str; 2], rows: [Row; 2]) {
    World::run(|w| {
        for (i, value) in values.into_iter().enumerate() {
            w.set(key, value);
            let mut view = ViewState::default();
            view.defaults(&w.raw());
            assert!(view.includes(&rows[i]));
            assert!(!view.includes(&rows[1 - i]));
        }
    })
}
fn issue(source: &str, repo: &str, pr: bool) -> Row {
    Row {
        source: source.into(),
        tracker: Tracker {
            repo: repo.into(),
            pr,
            ..Default::default()
        },
        ..Default::default()
    }
}
// witness: SET-TASKS-DEFAULT-SOURCE
#[test]
fn source() {
    filter(
        "tasks.default_source",
        ["github", "gitlab"],
        [
            issue("github", "org/ui", false),
            issue("gitlab", "org/ui", false),
        ],
    )
}
// witness: SET-TASKS-DEFAULT-FILTER-SELECTIONS
#[test]
fn repositories() {
    filter(
        "tasks.default_filter_selections",
        [
            "{repositories=[\"org/ui\"]}",
            "{repositories=[\"org/api\"]}",
        ],
        [
            issue("github", "org/ui", false),
            issue("github", "org/api", false),
        ],
    )
}
// witness: SET-TASKS-DEFAULT-VIEW-PRESET
#[test]
fn preset() {
    filter(
        "tasks.default_view_preset",
        ["issues", "prs"],
        [
            issue("github", "org/ui", false),
            issue("github", "org/ui", true),
        ],
    )
}

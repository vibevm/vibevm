#![deny(unsafe_code)]
use super::*;
use crate::commands::workspace_tui::prefs_effects_tests::World;

use super::super::tests_views::model;
fn sidebar(w: &World) -> Sidebar {
    let mut s = Sidebar::default();
    s.configure(
        &vibe_settings::agents::AgentSettings::resolve(&w.raw())
            .unwrap()
            .values,
    );
    s
}
// witness: SET-WORKSPACES-SORT-BY
#[test]
fn sorting() {
    World::run(|w| {
        let m = model(3, false);
        for (sort, first) in [("smart", 2), ("manual", 0)] {
            w.set("workspaces.sort_by", sort);
            let mut s = sidebar(&w);
            s.live = true;
            s.marks.insert(
                m.nodes[2].key.path.clone(),
                Agent {
                    rank: Rank::Attention,
                    ..Default::default()
                },
            );
            s.rank(&m, false, 0);
            assert_eq!(s.ordered(&m, &[0, 1, 2])[0], first);
        }
    })
}
// witness: SET-WORKSPACES-GROUP-BY
#[test]
fn grouping() {
    World::run(|w| {
        for (group, label) in [("status", "Status"), ("pr-status", "PR status")] {
            w.set("workspaces.group_by", group);
            assert_eq!(sidebar(&w).group_label(UiLang::En), label);
        }
    })
}
fn origin(key: &str, source: &str) {
    World::run(|w| {
        let m = model(2, false);
        for hide in [true, false] {
            w.set(key, hide);
            let mut s = sidebar(&w);
            s.facts.insert(
                m.nodes[0].key.path.clone(),
                settings::Facts {
                    origin: Some(source.into()),
                    ..Default::default()
                },
            );
            let ids = s.ordered(&m, &[0, 1]);
            assert!(ids.contains(&1));
            assert_eq!(ids.contains(&0), !hide);
        }
    })
}
// witness: SET-WORKSPACES-HIDE-CLI-CREATED
#[test]
fn cli() {
    origin("workspaces.hide_cli_created", "cli")
}
// witness: SET-WORKSPACES-HIDE-BOT-CREATED
#[test]
fn bots() {
    origin("workspaces.hide_bot_created", "bot")
}
// witness: SET-WORKSPACES-HIDE-AUTOMATION-GENERATED
#[test]
fn automation() {
    origin("workspaces.hide_automation_generated", "automation")
}
// witness: SET-WORKSPACES-CARD-PROPERTIES
#[test]
fn branch() {
    World::run(|w| {
        let mut m = model(1, false);
        let n = &mut m.nodes[0];
        n.branch = Some("topic".into());
        for (cards, expected) in [
            ("[\"status\",\"unread\",\"branch\"]", "wt · topic"),
            ("[\"status\",\"unread\"]", "wt"),
        ] {
            w.set("workspaces.card_properties", cards);
            assert_eq!(sidebar(&w).decorate(n, "wt".into()), expected);
        }
    })
}
// witness: SET-WORKSPACES-SHOW-AGENT-MODELS
#[test]
fn models() {
    World::run(|w| {
        let m = model(1, false);
        let n = &m.nodes[0];
        w.set(
            "workspaces.card_properties",
            "[\"status\",\"unread\",\"inline-agents\"]",
        );
        for show in [true, false] {
            w.set("workspaces.show_agent_models", show);
            let mut s = sidebar(&w);
            s.marks.insert(n.key.path.clone(), Agent::default());
            s.facts.insert(
                n.key.path.clone(),
                settings::Facts {
                    model: Some("example-model".into()),
                    ..Default::default()
                },
            );
            assert_eq!(s.decorate(n, "wt".into()).contains("example-model"), show);
        }
    })
}

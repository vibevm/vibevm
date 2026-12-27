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
        w.set(
            "workspaces.card_properties",
            r#"["branch","future","branch"]"#,
        );
        let s = sidebar(&w);
        let resolved = vibe_settings::agents::AgentSettings::resolve_checked(&w.raw()).unwrap();
        assert_eq!(
            resolved.values["workspaces"]["card_properties"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(toml::Value::as_str)
                .collect::<Vec<_>>(),
            ["status", "unread", "branch"]
        );
        assert_eq!(s.decorate(n, "wt".into()), "wt · topic");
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

#[test]
fn workspace_filters() {
    World::run(|w| {
        let mut m = model(2, false);
        m.nodes[1].branch = Some("main".into());
        let path = m.nodes[1].key.path.clone();
        for key in [
            // SET-WORKSPACES-HIDE-DEFAULT-BRANCH
            "hide_default_branch",
            // SET-WORKSPACES-HIDE-DETACHED-HEAD
            "hide_detached_head",
            // SET-WORKSPACES-HIDE-SLEEPING
            "hide_sleeping",
            // SET-WORKSPACES-HIDE-OTHER-DEVICES
            "hide_other_devices",
        ] {
            m.nodes[1].detached = key == "hide_detached_head";
            for hide in [true, false] {
                w.set(&format!("workspaces.{key}"), hide);
                let mut s = sidebar(&w);
                if key == "hide_default_branch" {
                    s.default_branch(Some("main".into()));
                }
                if key == "hide_sleeping" {
                    s.sleeping.insert(path.clone());
                }
                s.facts.insert(
                    path.clone(),
                    settings::Facts {
                        other_device: key == "hide_other_devices",
                        ..Default::default()
                    },
                );
                let rows = s.ordered(&m, &[0, 1]);
                assert!(rows.contains(&0));
                assert_eq!(rows.contains(&1), !hide, "{key}");
            }
        }
    });
}
#[test]
fn delete_confirmation() {
    World::run(|w| {
        let m = model(2, false);
        for skip in [true, false] {
            w.set("workspaces.skip_delete_confirm", skip);
            let s = sidebar(&w);
            // SET-WORKSPACES-SKIP-DELETE-CONFIRM
            assert_eq!(s.fast_remove(&m, Some(1)), skip);
            assert!(!s.fast_remove(&m, Some(0)));
        }
    });
}
#[test]
fn cards() {
    World::run(|w| {
        let m = model(1, false);
        let n = &m.nodes[0];
        w.set("workspaces.group_by", "none");
        w.set(
            "workspaces.card_properties",
            r#"["status","unread","inline-agents"]"#,
        );
        for (detail, title) in [("compact", "Title"), ("full", "Title · provider")] {
            w.set("workspaces.inline_agent_detail", detail);
            let mut s = sidebar(&w);
            s.marks.insert(
                n.key.path.clone(),
                Agent {
                    mark: "provider".into(),
                    ..Default::default()
                },
            );
            // SET-WORKSPACES-INLINE-AGENT-DETAIL
            assert_eq!(s.title(n, "Title".into(), UiLang::En), title);
        }
        for title in ["One", "Two"] {
            w.set(
                "workspaces.card_template",
                r#"{version=1,facts_version=1,root={element="Text",props={text="LABEL"}}}"#
                    .replace("LABEL", title),
            );
            // SET-WORKSPACES-CARD-TEMPLATE
            assert_eq!(sidebar(&w).title(n, "Title".into(), UiLang::En), title);
        }
    });
}

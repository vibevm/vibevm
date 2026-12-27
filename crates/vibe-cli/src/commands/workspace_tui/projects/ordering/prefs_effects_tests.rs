#![deny(unsafe_code)]
use super::*;
use crate::commands::workspace_tui::prefs_effects_tests::World;

// witness: SET-WORKSPACES-CHECKOUT-GROUP-OVERRIDES
#[test]
fn grouping() {
    World::run(|w| {
        w.set("workspaces.multi_checkout_grouping", "separate");
        for (host, checkout, order) in [
            ("other", "c", ["a", "c", "b"]),
            ("local", "d", ["a", "c", "b"]),
            ("local", "c", ["a", "b", "c"]),
        ] {
            let path = w.0.join(checkout);
            w.set(
                "workspaces.checkout_group_overrides",
                format!(
                    "{{ \"{REMOTE}\" = \"repository\", \"{host}:{}\" = \"separate\" }}",
                    path.display().to_string().replace("\\", "\\\\")
                ),
            );
            let mut rows = projects(&w);
            let settings = vibe_settings::agents::AgentSettings::resolve(&w.raw()).unwrap();
            arrange(&mut rows, &settings.values, |_| None);
            assert_eq!(rows.map(|p| p.id), order);
        }
    })
}

const REMOTE: &str = "https://example.invalid/team/shared.git";

fn projects(w: &World) -> [Project; 3] {
    ["a", "b", "c"].map(|id| {
        let mut p = Project::new(&w.0.join(id), Kind::Git, "local");
        p.id = id.into();
        p.remote = Some(if id == "b" { "other" } else { REMOTE }.into());
        p
    })
}
#[test]
fn checkout_order() {
    World::run(|w| {
        let order = || {
            let mut rows = projects(&w);
            let settings = vibe_settings::agents::AgentSettings::resolve(&w.raw()).unwrap();
            arrange(&mut rows, &settings.values, |p| {
                (p.id == "b").then_some(SystemTime::UNIX_EPOCH)
            });
            rows.map(|p| p.id)
        };
        w.set("workspaces.project_order_by", "manual");
        w.set("workspaces.multi_checkout_grouping", "repository");
        // SET-WORKSPACES-MULTI-CHECKOUT-GROUPING
        assert_eq!(order(), ["a", "c", "b"]);
        w.set("workspaces.multi_checkout_grouping", "separate");
        assert_eq!(order(), ["a", "b", "c"]);
        // SET-WORKSPACES-PROJECT-ORDER-BY
        w.set("workspaces.project_order_by", "recent");
        assert_eq!(order(), ["b", "a", "c"]);
    });
}

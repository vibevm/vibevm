#![deny(unsafe_code)]
use super::*;
use crate::commands::workspace_tui::prefs_effects_tests::World;

// witness: SET-WORKSPACES-CHECKOUT-GROUP-OVERRIDES
#[test]
fn grouping() {
    World::run(|w| {
        w.set("workspaces.multi_checkout_grouping", "repository");
        for (mode, order) in [
            ("separate", ["a", "b", "c"]),
            ("repository", ["a", "c", "b"]),
        ] {
            let path = w.0.join("c");
            w.set(
                "workspaces.checkout_group_overrides",
                format!(
                    "{{ \"local:{}\" = \"{mode}\" }}",
                    path.display().to_string().replace("\\", "\\\\")
                ),
            );
            let mut rows = ["a", "b", "c"].map(|id| {
                let mut p = Project::new(&w.0.join(id), Kind::Git, "local");
                p.id = id.into();
                p.remote = Some(if id == "b" { "other" } else { "shared" }.into());
                p
            });
            let settings = vibe_settings::agents::AgentSettings::resolve(&w.raw()).unwrap();
            arrange(&mut rows, &settings.values, |_| None);
            assert_eq!(rows.map(|p| p.id), order);
        }
    })
}

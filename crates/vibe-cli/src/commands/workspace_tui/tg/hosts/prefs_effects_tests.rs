#![deny(unsafe_code)]
use super::*;
use crate::commands::workspace_tui::prefs_effects_tests::World;

// witness: SET-REMOTE-MACHINE-NAME
#[test]
fn caption() {
    World::run(|w| {
        use crate::commands::tree::tui::theme::{PaletteName, Tier};
        let mut view = View {
            store: Some(Hosts::open(&w.0).unwrap()),
            ..Default::default()
        };
        let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
        for name in ["desk", "lab"] {
            w.set("remote.machine_name", name);
            let path = crate::commands::prefs::layer_paths(&w.0).unwrap().l1;
            view.caption = discover(view.store.as_mut().unwrap(), &path, &w.0).unwrap();
            assert!(
                view.lines(UiLang::En, &theme, 100, 20)
                    .iter()
                    .any(|l| l.to_string() == format!("This computer: {name} · Rename"))
            );
        }
    })
}

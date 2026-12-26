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
                    .any(|l| l.to_string() == format!("This computer: {name} · R Rename"))
            );
        }
    })
}

#[test]
fn inline_rename_and_reset() {
    World::run(|w| {
        let mut view = View {
            store: Some(Hosts::open(&w.0).unwrap()),
            ..Default::default()
        };
        for c in "r  Лаборатория  ".chars() {
            assert!(view.handle(KeyCode::Char(c)));
        }
        assert!(view.captures());
        view.handle(KeyCode::Enter);
        assert!(!view.captures());
        assert_eq!(
            w.raw().l1["agents"]["remote"]["machine_name"].as_str(),
            Some("Лаборатория")
        );
        let path = crate::commands::prefs::layer_paths(&w.0).unwrap().l1;
        assert_eq!(
            discover(view.store.as_mut().unwrap(), &path, &w.0).unwrap(),
            view.caption
        );
        view.handle(KeyCode::Char('И'));
        view.handle(KeyCode::Esc);
        assert_eq!(view.caption.as_deref(), Some("Лаборатория"));
        view.handle(KeyCode::Char('r'));
        view.handle(KeyCode::Enter);
        assert_eq!(view.caption, Some(machine_name(None)));
        assert_eq!(
            w.raw().l1["agents"]["remote"]["machine_name"].as_str(),
            Some("")
        );
    })
}
#[test]
fn sanitized_hostname_fallback() {
    assert_eq!(sanitize(" \tbox\n42 "), "box42");
    assert_eq!(sanitize(&"ж".repeat(300)).chars().count(), 255);
    let name = machine_name(Some("  "));
    assert!(!name.is_empty());
    assert_eq!(name, machine_name(None));
    if let Ok(host) = std::fs::read_to_string("/proc/sys/kernel/hostname") {
        assert_eq!(name, sanitize(&host));
    }
}

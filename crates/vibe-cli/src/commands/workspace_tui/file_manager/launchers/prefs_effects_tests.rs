#![deny(unsafe_code)]
use super::*;
use crate::commands::workspace_tui::prefs_effects_tests::World;

// witness: SET-GENERAL-OPEN-IN-APPS
#[test]
fn launcher() {
    World::run(|w| {
        let exe = std::env::current_exe().unwrap();
        let target = w.0.join("file with spaces");
        for arg in ["--wait", "--reuse"] {
            w.set(
                "general.open_in_apps",
                format!(
                    "[{{id=\"editor\",label=\"Editor\",command={},args=[\"{arg}\"]}}]",
                    serde_json::to_string(&exe).unwrap()
                ),
            );
            let cmd = entries(&w.resolved())[0].command(&target).unwrap();
            assert_eq!(
                cmd.get_args().collect::<Vec<_>>(),
                [std::ffi::OsStr::new(arg), target.as_os_str()]
            );
        }
    })
}
// witness: SET-APPEARANCE-SHOW-DOTFILES-BY-WORKSPACE
#[test]
fn hidden() {
    World::run(|w| {
        use super::super::{FileManagerMode, FileManagerWidget};
        use crate::commands::workspace_tui::shell::ViewPrefs;
        let widget = || FileManagerWidget::new(FileManagerMode::SinglePane, w.0.clone(), None);
        let mut files = widget();
        let mut embedded = widget();
        for show in [false, true] {
            w.set("appearance.show_dotfiles_by_workspace", show);
            ViewPrefs::read(&w.resolved()).apply(&mut files, &mut embedded, &w.0);
            for widget in [&mut files, &mut embedded] {
                let pane = &mut widget.panes[0];
                pane.update(vec![(w.0.join(".hidden"), false)], false);
                assert_eq!(pane.visible().any(|(p, _)| p.ends_with(".hidden")), show);
            }
        }
    })
}

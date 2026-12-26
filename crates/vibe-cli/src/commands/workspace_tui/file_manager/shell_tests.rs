#![deny(unsafe_code)]
use super::*;
#[test]
// effect-witness: SET-APPEARANCE-SHOW-DOTFILES-BY-WORKSPACE
fn shell_workspace_dotfiles() {
    let root = PathBuf::from("workspace");
    let mut w = FileManagerWidget::new(FileManagerMode::SinglePane, root.clone(), None);
    let mut other = FileManagerWidget::new(FileManagerMode::SinglePane, root.clone(), None);
    for value in [false, true] {
        let prefs = vibe_settings::resolver::resolve(
            vibe_settings::loader::LayeredRaw {
                l1: toml::from_str(&format!(
                    "agents.appearance.show_dotfiles_by_workspace.workspace={value}"
                ))
                .unwrap(),
                ..Default::default()
            },
            &crate::commands::tree::tui::settings::build_schema(),
            Default::default(),
            Default::default(),
        );
        super::super::shell::ViewPrefs::read(&prefs).apply(&mut w, &mut other, &root);
        w.panes[0].update(vec![(root.join(".hidden"), false)], false);
        assert_eq!(
            w.panes[0].visible().any(|(p, _)| p.ends_with(".hidden")),
            value
        );
    }
}

#[test]
// effect-witness: SET-GENERAL-PREVIEW-TABS
fn single_click_preview() {
    let mut w = FileManagerWidget::new(FileManagerMode::SinglePane, "workspace".into(), None);
    for enabled in [false, true] {
        let prefs = vibe_settings::resolver::resolve(
            vibe_settings::loader::LayeredRaw {
                l1: toml::from_str(&format!("agents.general.preview_tabs={enabled}")).unwrap(),
                ..Default::default()
            },
            &crate::commands::tree::tui::settings::build_schema(),
            Default::default(),
            Default::default(),
        );
        w.configure_preview(&prefs);
        w.preview_click(false);
        assert_eq!(w.preview, enabled.then_some('q'));
    }
}

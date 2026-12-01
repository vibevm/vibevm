use super::*;
use crate::commands::workspace_tui::tui_store::contrib::{ManagedPackage, PublishTarget};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyModifiers};

#[test]
fn staged_workbench_opens_review_and_cancel_never_writes_to_target() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let pkg = tmp.path().join("package");
    let dest = tmp.path().join("registry");
    std::fs::create_dir(&pkg)?;
    std::fs::create_dir(&dest)?;
    std::fs::write(
        pkg.join("vibe.toml"),
        "[package]\ngroup='org.demo'\nname='one'\nversion='1.0.0'\nkind='flow'\nlicense='UPL-1.0'\n",
    )?;
    let mut app = WorkspaceApp::new(Screen::Contribute, None, tmp.path().into(), None, true);
    app.layout = Some(tui_store::TuiStoreLayout::from_settings_dir(
        tmp.path().join("prefs"),
    ));
    app.activate_contrib();
    for (id, path) in [("one", pkg), ("skip", tmp.path().join("missing"))] {
        assert!(app.contrib.store.manage(
            ManagedPackage {
                id: id.into(),
                path: path.display().to_string(),
                staged: true
            },
            Some("everything")
        ));
    }
    app.contrib.store.set_staged_in("everything", "skip", false);
    app.contrib
        .store
        .area_publish_defaults
        .push(AreaPublishDefaults {
            area_id: "everything".into(),
            settings: PublishSettings {
                targets: vec![PublishTarget::Local {
                    path: dest.display().to_string(),
                }],
                ..Default::default()
            },
        });
    let key = |code| Event::Key(KeyEvent::new(code, KeyModifiers::NONE));
    let _ = shell::handle(&key(KeyCode::Char('P')), &mut app)?;
    assert!(matches!(app.composer.overlay, Some(Overlay::Confirm(_))));
    let _ = shell::handle(&key(KeyCode::Enter), &mut app)?;
    assert!(app.composer.overlay.is_none());
    assert_eq!(std::fs::read_dir(dest)?.count(), 0);
    Ok(())
}

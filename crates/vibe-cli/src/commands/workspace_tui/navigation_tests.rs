use super::*;

#[test]
fn universal_keys_open_and_close_on_every_screen() -> Result<()> {
    let mut a = app(Some(tree()), UiLang::En);
    for screen in [
        Screen::Tree,
        Screen::Repos,
        Screen::Network,
        Screen::Contribute,
        Screen::Settings,
    ] {
        a.active = screen;
        let _ = shell::handle(&key(KeyCode::F(1)), &mut a)?;
        assert!(a.omni.search.is_open());
        assert_eq!(a.omni.search.context, screen);
        let _ = shell::handle(&key(KeyCode::Esc), &mut a)?;
        let _ = shell::handle(
            &Event::Key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL)),
            &mut a,
        )?;
        assert!(a.omni.search.is_open());
        let _ = shell::handle(&key(KeyCode::Esc), &mut a)?;
        assert_eq!(a.active, screen);
    }
    Ok(())
}
#[test]
fn search_opens_exact_setting_and_refuses_to_hide_its_draft() -> Result<()> {
    let mut a = app(Some(tree()), UiLang::En);
    let _ = shell::handle(&key(KeyCode::F(1)), &mut a)?;
    for c in "vibe.tree.palette".chars() {
        let _ = shell::handle(&key(KeyCode::Char(c)), &mut a)?;
    }
    let _ = shell::handle(&key(KeyCode::Enter), &mut a)?;
    assert_eq!(a.active, Screen::Settings);
    assert_eq!(
        a.settings.as_ref().unwrap().open_page.as_deref(),
        Some("vibe.prefs.appearance.palette")
    );
    let _ = shell::handle(&key(KeyCode::Right), &mut a)?;
    let _ = shell::handle(&key(KeyCode::F(1)), &mut a)?;
    assert!(a.settings.as_ref().unwrap().has_unsaved_changes());
    assert!(!a.omni.search.is_open());
    assert!(a.flash.is_some());
    Ok(())
}
#[test]
fn published_package_round_trip_and_chooser_use_exact_versions() -> Result<()> {
    let mut project = tree();
    project.project.self_coord = "group/needle".into();
    let mut a = app(Some(project), UiLang::En);
    a.repos = repos::profile_nav_fixture(false);
    a.active = Screen::Tree;
    let _ = shell::handle(&key(KeyCode::Char('g')), &mut a)?;
    assert_eq!(a.active, Screen::Repos);
    let screen = snapshot_headless(&mut a, 150, 30, &[])?;
    assert!(screen.contains("Open in Project Tree"));
    assert!(screen.contains("1.10.0"));
    let _ = shell::handle(&key(KeyCode::Char('g')), &mut a)?;
    assert_eq!(a.active, Screen::Tree);
    a.repos = repos::profile_nav_fixture(true);
    let _ = shell::handle(&key(KeyCode::Char('g')), &mut a)?;
    assert_eq!(a.active, Screen::Tree);
    assert!(snapshot_headless(&mut a, 150, 30, &[])?.contains("Choose repository"));
    let _ = shell::handle(&key(KeyCode::Down), &mut a)?;
    let _ = shell::handle(&key(KeyCode::Enter), &mut a)?;
    assert_eq!(a.active, Screen::Repos);
    assert!(snapshot_headless(&mut a, 150, 30, &[])?.contains("2.0.0"));
    Ok(())
}

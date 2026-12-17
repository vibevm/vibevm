use super::*;

#[test]
fn universal_keys_open_and_close_on_every_screen() -> Result<()> {
    let mut a = app(Some(tree()), UiLang::En);
    for screen in Screen::ORDER {
        a.active = screen;
        let _ = shell::handle(&key(KeyCode::F(1)), &mut a)?;
        assert!(a.omni.search.is_open());
        assert_eq!(a.omni.search.context, screen);
        let _ = shell::handle(&key(KeyCode::Esc), &mut a)?;
        let _ = shell::handle(
            &Event::Key(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::CONTROL)),
            &mut a,
        )?;
        assert!(a.omni.search.is_open());
        let _ = shell::handle(&key(KeyCode::Esc), &mut a)?;
        assert_eq!(a.active, screen);
        let _ = shell::handle(
            &Event::Key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL)),
            &mut a,
        )?;
        assert!(!a.omni.search.is_open(), "{screen:?}");
    }
    Ok(())
}

#[test]
fn ctrl_k_opens_commit_screen_and_returns_through_live_shell() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().canonicalize()?;
    assert!(
        std::process::Command::new("git")
            .current_dir(&root)
            .args(["init", "-qb", "main"])
            .status()?
            .success()
    );
    std::fs::write(root.join("pending.txt"), "pending")?;
    let mut a = WorkspaceApp::new(Screen::Worktrees, None, root.clone(), None, true);
    a.refresh_worktrees(Some((root.join(".git"), root.clone())));
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while a.worktrees.pending_focus().is_some() || a.worktrees.checkouts().count() != 1 {
        a.probe_tick();
        assert!(
            std::time::Instant::now() < deadline,
            "inventory load timed out"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    let _ = snapshot_headless(&mut a, 160, 30, &[])?;
    let _ = shell::handle(
        &Event::Key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL)),
        &mut a,
    )?;
    assert!(!a.omni.search.is_open());
    assert_eq!(a.active, Screen::Commit);
    assert!(a.worktrees.commit_modal.is_none());
    assert_eq!(a.return_stack.peek().unwrap().screen, Screen::Worktrees);
    let _ = shell::handle(
        &Event::Key(KeyEvent::new(KeyCode::Backspace, KeyModifiers::ALT)),
        &mut a,
    )?;
    assert_eq!(a.active, Screen::Worktrees);
    assert!(a.return_stack.is_empty());
    assert!(!a.omni.search.is_open());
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

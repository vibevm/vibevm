#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::*;
#[test]
fn vfs3_twelve_tabs_zen_chrome_hits_escalation_dirty_refusal_and_nav_intent_path_transfer()
-> Result<()> {
    let mut a = app(Some(tree()), UiLang::En);
    let full = snapshot_headless(&mut a, 170, 25, &[])?;
    for s in Screen::ORDER {
        assert!(
            full.lines()
                .nth(1)
                .unwrap()
                .contains(&format!("{} ", s.digit()))
        )
    }
    let _ = shell::handle(&key(KeyCode::F(11)), &mut a)?;
    assert_eq!(a.mode, ShellMode::FullScreen);
    assert!(a.mouse.hits.hit(0, 0).is_none());
    assert!(
        !snapshot_headless(&mut a, 170, 25, &[])?
            .lines()
            .next()
            .unwrap()
            .contains(&format!("{} Worktrees", Screen::Worktrees.digit()))
    );
    assert!(a.navigate(Screen::Repos, NavIntent::Plain));
    assert_eq!(a.mode, ShellMode::FullScreen);
    let root = a.root.clone();
    assert!(!a.navigate(Screen::Tree, NavIntent::OpenProject(root.join("missing"))));
    assert_eq!(
        (&a.root, a.active, a.mode),
        (&root, Screen::Repos, ShellMode::FullScreen)
    );
    assert!(a.navigate(
        Screen::Files,
        NavIntent::OpenFiles {
            left: "/left".into(),
            right: Some("/right".into())
        }
    ));
    assert_eq!(a.mode, ShellMode::Full);
    assert_eq!(a.files.root(0), PathBuf::from("/left"));
    assert_eq!(a.files.root(1), std::path::Path::new("/right"));
    assert!(a.flash.is_some());
    assert!(a.navigate(Screen::Settings, NavIntent::Plain));
    a.settings
        .as_mut()
        .unwrap()
        .open_page_focused("vibe.prefs.appearance.palette", "vibe.tree.palette");
    let _ = shell::handle(&key(KeyCode::Right), &mut a)?;
    a.toggle_mode();
    assert!(!a.navigate(
        Screen::Files,
        NavIntent::OpenFiles {
            left: "/changed".into(),
            right: None
        }
    ));
    assert_eq!(
        (&a.root, a.active, a.mode),
        (&root, Screen::Settings, ShellMode::FullScreen)
    );
    assert_eq!(a.files.root(0), PathBuf::from("/left"));
    Ok(())
}
#[test]
fn vfs3_ctrl_shift_z_russian_ya_alt_shift_and_literal_cyrillic_text_preserved() -> Result<()> {
    use KeyModifiers as M;
    let mut app = app(Some(tree()), UiLang::Ru);
    for (c, m) in [
        ('я', M::CONTROL | M::SHIFT),
        ('Я', M::CONTROL),
        ('Я', M::ALT | M::SHIFT),
        ('z', M::ALT),
        ('Z', M::CONTROL),
    ] {
        let before = app.mode;
        let _ = shell::handle(&Event::Key(KeyEvent::new(KeyCode::Char(c), m)), &mut app)?;
        assert_ne!(before, app.mode)
    }
    let mode = app.mode;
    for c in ['z', 'я'] {
        let _ = shell::handle(
            &Event::Key(KeyEvent::new(KeyCode::Char(c), M::CONTROL)),
            &mut app,
        )?;
        assert_eq!(app.mode, mode)
    }
    let _ = shell::handle(&key(KeyCode::F(1)), &mut app)?;
    for c in "яцщф".chars() {
        let _ = shell::handle(&key(KeyCode::Char(c)), &mut app)?;
    }
    assert_eq!(app.omni.search.query, "яцщф");
    Ok(())
}
#[test]
fn vfs3_dir_meta_cache_enforces_entry_and_byte_lru_caps_and_corrupt_fallback() -> Result<()> {
    use std::path::Path;
    use tui_store::dir_meta_cache::*;
    let mut cache = DirMetaCache::default();
    let row = |i: usize| DirMeta {
        path: i.to_string().into(),
        ..Default::default()
    };
    for i in 0..1024 {
        cache.insert(row(i))
    }
    assert!(cache.get(Path::new("0")).is_some());
    cache.insert(row(1024));
    assert!(cache.get(Path::new("1")).is_none());
    let tmp = tempfile::tempdir()?;
    let layout = tui_store::TuiStoreLayout::from_settings_dir(tmp.path());
    for i in 0..3 {
        cache.insert(DirMeta {
            vibe_coord: Some("v".repeat(800_000)),
            ..row(i)
        })
    }
    cache.save(&layout)?;
    let path = layout.root().join("dir_meta_cache.json");
    assert!(std::fs::metadata(&path)?.len() <= 2 * 1024 * 1024);
    let mut loaded = DirMetaCache::load(&layout);
    assert!(loaded.get(Path::new("0")).is_none());
    assert!(loaded.get(Path::new("2")).is_some());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&path)?.permissions().mode() & 0o777,
            0o600
        );
    }
    std::fs::write(path, b"{")?;
    assert!(DirMetaCache::load(&layout).get(Path::new("2")).is_none());
    Ok(())
}

#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");

use super::*;
use crate::commands::tree::model::{Boot, IndexLane, Project, SCHEMA_VERSION};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

mod navigation {
    include!("navigation_tests.rs");
}

fn tree() -> PackageTree {
    PackageTree {
        schema_version: SCHEMA_VERSION,
        generated_at: None,
        tool_version: None,
        project: Project {
            root: "/tmp".into(),
            name: None,
            is_workspace: false,
            self_coord: "test/project".into(),
        },
        roots: vec![],
        packages: vec![],
        boot: Boot {
            renamed_anchors: vec![],
            static_lane_name: "STATIC.md".into(),
            static_md: None,
            index_md: IndexLane {
                present: false,
                state: crate::commands::tree::model::LaneState::Absent,
                error: None,
                path: String::new(),
                static_pointer: None,
                entries: vec![],
            },
        },
        in_place_specs: vec![],
        diagnostics: vec![],
    }
}
fn key(code: KeyCode) -> Event {
    Event::Key(KeyEvent::new(code, KeyModifiers::NONE))
}
fn app(tree: Option<PackageTree>, lang: UiLang) -> WorkspaceApp {
    let mut app = WorkspaceApp::new(
        Screen::Repos,
        tree,
        PathBuf::from("/nonexistent"),
        None,
        true,
    );
    app.lang = lang;
    app
}
#[test]
fn resize_repaints_on_both_screens() -> Result<()> {
    let mut app = app(Some(tree()), UiLang::En);
    assert!(matches!(
        shell::handle(&Event::Resize(80, 24), &mut app)?,
        Control::Changed
    ));
    app.active = Screen::Tree;
    assert!(matches!(
        shell::handle(&Event::Resize(100, 30), &mut app)?,
        Control::Changed
    ));
    Ok(())
}
#[test]
fn disabled_tree_and_notice_are_localized() -> Result<()> {
    for (lang, label, notice) in [
        (UiLang::En, "Tree", "No Vibe project"),
        (UiLang::Ru, "Дерево", "В текущей директории"),
    ] {
        let mut app = app(None, lang);
        let text = snapshot_headless(
            &mut app,
            160,
            24,
            &[key(KeyCode::Char(Screen::Tree.digit()))],
        )?;
        assert_eq!(app.active, Screen::Repos);
        assert!(text.contains(label));
        assert!(text.contains(notice));
        let _ = shell::handle(&key(KeyCode::F(4)), &mut app)?;
        assert_eq!(app.active, Screen::Network);
        let _ = shell::handle(&key(KeyCode::F(4)), &mut app)?;
        assert_eq!(app.active, Screen::Projects);
        let _ = shell::handle(&key(KeyCode::F(4)), &mut app)?;
        assert_eq!(app.active, Screen::Bookmarks);
    }
    Ok(())
}
#[test]
fn settings_switches_and_propagates_language_and_theme() -> Result<()> {
    let mut app = app(Some(tree()), UiLang::En);
    let _ = shell::handle(&key(KeyCode::F(9)), &mut app)?;
    assert_eq!(app.active, Screen::Settings);
    let tmp = tempfile::tempdir()?;
    let settings = app.settings.as_mut().unwrap();
    settings.bind_paths(
        tmp.path().join("user.toml"),
        tmp.path().join("settings.toml"),
        tmp.path().join("settings.local.toml"),
    );
    settings.open_page_focused("vibe.prefs.appearance.language", "vibe.ui.language");
    let codes = crate::commands::lang::language_codes();
    let ru = codes.iter().position(|&code| code == "ru").unwrap();
    let system = codes.iter().position(|&code| code == "system").unwrap();
    for _ in 0..(ru + codes.len() - system) % codes.len() {
        let _ = shell::handle(&key(KeyCode::Right), &mut app)?;
    }
    assert_eq!(app.lang, UiLang::Ru);
    let screen = snapshot_headless(&mut app, 160, 30, &[])?;
    assert!(screen.contains("Палитра") && screen.contains("Страницы") && screen.contains("Язык"));
    let ctrl_s = Event::Key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
    let _ = shell::handle(&ctrl_s, &mut app)?;
    let settings = app.settings.as_mut().unwrap();
    let mut raw = vibe_settings::loader::LayeredRaw::default();
    raw.l1 = toml::from_str("[vibe.tree]\npalette='rose-pine'\n[vibe.ui]\nlanguage='ru'\n")?;
    settings.prefs = vibe_settings::resolver::resolve(
        raw,
        &settings.schema,
        Default::default(),
        Default::default(),
    );
    app.settings
        .as_mut()
        .unwrap()
        .open_page_focused("vibe.prefs.appearance.palette", "vibe.tree.palette");
    let _ = shell::handle(&key(KeyCode::Right), &mut app)?;
    assert_eq!(app.theme.palette_name(), "catppuccin-mocha");
    let _ = shell::handle(&ctrl_s, &mut app)?;
    let _ = shell::handle(&key(KeyCode::Char(Screen::Repos.digit())), &mut app)?;
    assert_eq!(app.active, Screen::Repos);
    assert_eq!(
        app.theme.palette_name(),
        app.tree
            .as_ref()
            .map(|t| t.theme.palette_name())
            .unwrap_or("")
    );
    assert!(snapshot_headless(&mut app, 160, 24, &[])?.contains("Настройки"));
    Ok(())
}
#[test]
fn available_tree_switches_and_search_captures_digits() -> Result<()> {
    for lang in [UiLang::En, UiLang::Ru] {
        let mut app = app(Some(tree()), lang);
        let _ = shell::handle(&key(KeyCode::Char(Screen::Tree.digit())), &mut app)?;
        assert_eq!(app.active, Screen::Tree);
        let _ = shell::handle(&key(KeyCode::F(4)), &mut app)?;
        assert_eq!(app.active, Screen::Repos);
        let _ = shell::handle(&key(KeyCode::Char(Screen::Repos.digit())), &mut app)?;
        assert_eq!(app.active, Screen::Repos);
        let _ = shell::handle(&key(KeyCode::Char('/')), &mut app)?;
        assert!(app.repos.captures_keys());
        let _ = shell::handle(&key(KeyCode::Char(Screen::Tree.digit())), &mut app)?;
        assert_eq!(app.active, Screen::Repos);
        let _ = shell::handle(&key(KeyCode::Esc), &mut app)?;
        let _ = shell::handle(&key(KeyCode::Char(Screen::Tree.digit())), &mut app)?;
        assert_eq!(app.active, Screen::Tree);
        let _ = shell::handle(&key(KeyCode::Char(Screen::Repos.digit())), &mut app)?;
        assert_eq!(app.active, Screen::Repos);
    }
    Ok(())
}

#[path = "vfs3_tests.rs"]
mod vfs3_tests;

#[path = "tab_layout_tests.rs"]
mod tab_layout_tests;

#![deny(unsafe_code)]
use super::{WorkspaceActionBundle, user_keymap::UserKeymapState};
use std::fs;
use vibe_actions::{ActionAddr, Key};

#[test]
fn migrate_valid_only_once_and_keep_canonical_precedence() {
    let b = WorkspaceActionBundle::build();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("keymap.toml");
    let settings = dir.path().join("settings.toml");
    fs::write(
        &settings,
        "[other]\nkeep=42\n[agents.keybindings.common]\neditor_save='Ctrl+F8'\n",
    )
    .unwrap();
    fs::write(
        &path,
        r#"schema=1
[bindings]
"action://vibe.editor/save"=["Ctrl+F9"]
"action://vibe.prefs/search"=["F7","F8"]
"action://core/zen"=["F5"]
"action://vibe.editor/find"=["Ctrl+Bogus"]
"#,
    )
    .unwrap();
    let state = UserKeymapState::from_path(path.clone(), &b);
    assert_eq!(state.issues().len(), 1);
    assert_eq!(state.issues()[0].line, Some(6));
    let old = fs::read_to_string(&path).unwrap();
    assert!(!old.contains("/save") && !old.contains("/search"));
    assert!(old.contains("/zen") && old.contains("Ctrl+Bogus"));
    let text = fs::read_to_string(&settings).unwrap();
    let table: toml::Table = toml::from_str(&text).unwrap();
    assert_eq!(table["other"]["keep"].as_integer(), Some(42));
    assert_eq!(
        table["agents"]["keybindings"]["common"]["global_settings_search"].as_str(),
        Some("F7, F8")
    );
    let save = ActionAddr::new("vibe.editor", "save").unwrap();
    let search = ActionAddr::new("vibe.prefs", "search").unwrap();
    let mut restarted = UserKeymapState::from_path(path.clone(), &b);
    assert_eq!(fs::read_to_string(&settings).unwrap(), text);
    assert_eq!(
        restarted.effective_keymap().primary_label(&save).as_deref(),
        Some("Ctrl+F8")
    );
    assert_eq!(restarted.effective_keymap().bindings_for(&search).len(), 2);
    restarted.unbind_all(&b, &search).unwrap();
    assert!(
        restarted
            .effective_keymap()
            .bindings_for(&search)
            .is_empty()
    );
    assert!(
        fs::read_to_string(&settings)
            .unwrap()
            .contains("global_settings_search = false")
    );
    restarted.reset_one(&b, &search).unwrap();
    assert!(
        !fs::read_to_string(&settings)
            .unwrap()
            .contains("global_settings_search")
    );
    assert!(!restarted.is_modified(&search, &b.keymap));
}

#[test]
fn stale_or_corrupt_settings_cannot_be_overwritten() {
    let b = WorkspaceActionBundle::build();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("keymap.toml");
    let settings = dir.path().join("settings.toml");
    let save = ActionAddr::new("vibe.editor", "save").unwrap();
    let mut state = UserKeymapState::from_path(path.clone(), &b);
    fs::write(&settings, "[broken").unwrap();
    for _ in 0..2 {
        assert!(
            state
                .replace_primary(&b, &save, Key::parse("Ctrl+F8").unwrap(), false)
                .is_err()
        );
        assert_eq!(fs::read_to_string(&settings).unwrap(), "[broken");
        assert!(!state.is_modified(&save, &b.keymap));
        state = UserKeymapState::from_path(path.clone(), &b);
        assert!(
            state
                .issue_banner(super::UiLang::En)
                .unwrap()
                .contains("settings.toml")
        );
    }
}

#[test]
fn external_keys_cannot_write_legacy_overrides() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("keymap.toml");
    let b = WorkspaceActionBundle::build();
    let mut state = UserKeymapState::from_path(path.clone(), &b);
    for (group, name) in [
        ("vibe.editor", "copy"),
        ("vibe.editor", "paste"),
        ("vibe.agents", "pane.find.next"),
        ("vibe.agents", "pane.find.prev"),
    ] {
        let addr = ActionAddr::new(group, name).unwrap();
        assert!(!b.is_rebindable(&addr));
        assert!(state.unbind_all(&b, &addr).is_err());
    }
    assert!(!path.exists());
}

#[test]
fn every_personal_key_is_owned_and_external_aliases_are_fixed() {
    use super::register_keymap::OWNERS;
    use vibe_settings::schema::register::{Access, inventory};
    let b = WorkspaceActionBundle::build();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("keymap.toml");
    let mut state = UserKeymapState::from_path(path.clone(), &b);
    for row in inventory().filter(|r| r.id.starts_with("KEY-")) {
        if matches!(
            row.id,
            "KEY-SIDEBAR-FILE-DELETE" | "KEY-SIDEBAR-FILE-TOGGLE-DOTFILES"
        ) {
            assert!(!OWNERS.values().flatten().any(|r| r.id == row.id));
        } else if row.access == Access::Personal {
            assert!(
                OWNERS.values().flatten().any(|r| r.id == row.id),
                "{}",
                row.id
            );
        } else {
            for &(_, group, name) in super::super::shortcuts_view::aliases::ACTIONS
                .iter()
                .filter(|x| x.0 == row.id)
            {
                let addr = ActionAddr::new(group, name).unwrap();
                assert!(!b.is_rebindable(&addr));
                assert!(
                    state
                        .replace_primary(&b, &addr, Key::parse("Ctrl+F8").unwrap(), false)
                        .is_err()
                );
                assert!(state.reset_one(&b, &addr).is_err());
            }
        }
    }
    assert!(!path.exists());
}
#[test]
fn local_overrides_personal_and_search_survives_quick_edit() {
    let b = WorkspaceActionBundle::build();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("keymap.toml");
    let root = dir.path().join("workspace");
    let local = root.join(".vibe");
    fs::create_dir_all(&local).unwrap();
    let search = ActionAddr::new("core", "search").unwrap();
    let quick = ActionAddr::new("vibe.files", "quick").unwrap();
    let mut state = UserKeymapState::from_path(path.clone(), &b);
    state
        .replace_primary(&b, &search, Key::parse("Ctrl+F8").unwrap(), false)
        .unwrap();
    state.bind_root(&root, &b);
    assert_eq!(
        state.effective_keymap().primary_label(&search).as_deref(),
        Some("Ctrl+F8")
    );
    fs::write(
        local.join("settings.local.toml"),
        "agents.keybindings.common.nav_search_everything=\"Ctrl+F9\"",
    )
    .unwrap();
    let mut state = UserKeymapState::from_workspace(path.clone(), &b, Some(root));
    assert_eq!(
        state.effective_keymap().primary_label(&search).as_deref(),
        Some("Ctrl+F9")
    );
    state
        .replace_primary(&b, &quick, Key::parse("Ctrl+F7").unwrap(), false)
        .unwrap();
    assert_eq!(
        state.effective_keymap().primary_label(&search).as_deref(),
        Some("Ctrl+F9")
    );
    state
        .replace_primary(&b, &search, Key::parse("Ctrl+F10").unwrap(), false)
        .unwrap();
    assert_eq!(
        state.effective_keymap().primary_label(&search).as_deref(),
        Some("Ctrl+F10")
    );
    assert!(
        fs::read_to_string(local.join("settings.local.toml"))
            .unwrap()
            .contains("Ctrl+F10")
    );
    let global = UserKeymapState::from_path(path, &b);
    for (addr, label) in [(search, "Ctrl+F8"), (quick, "Ctrl+F7")] {
        assert_eq!(
            global.effective_keymap().primary_label(&addr).as_deref(),
            Some(label)
        );
    }
}

#[test]
fn live_personal_actions_use_saved_keys_only_outside_capture() {
    use super::super::{Screen, WorkspaceApp, shell, shortcuts_view};
    for (group, name, screen) in [
        ("vibe.agents", "browser.address", Screen::Agents),
        ("vibe.agents", "chat.find", Screen::Agents),
        ("vibe.agents", "chat.terminal", Screen::Agents),
        ("vibe.agents", "workspace.toggle.board", Screen::Agents),
        ("vibe.files", "markdown.new", Screen::Files),
        ("vibe.files", "markdown.open", Screen::Files),
        ("vibe.worktrees", "sidebar.right", Screen::Worktrees),
        ("vibe.worktrees", "checks", Screen::Worktrees),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("keymap.toml");
        let mut app = WorkspaceApp::new(screen, None, dir.path().to_owned(), None, true);
        app.user_keymap = UserKeymapState::from_path(path.clone(), &app.actions);
        let addr = ActionAddr::new(group, name).unwrap();
        let key = Key::parse("Ctrl+F8").unwrap();
        let event = shortcuts_view::event(key).unwrap();
        let before = app.worktree_prefs.right_pane_visible;
        let status = app.roster.pult.stage.status.clone();
        let _ = shell::handle(&event, &mut app).unwrap();
        assert_eq!(app.active, screen);
        assert_eq!(app.roster.pult.stage.status, status);
        assert_eq!(app.worktree_prefs.right_pane_visible, before);
        assert!(!app.files.captures() && app.flash.is_none(), "{name}");
        app.user_keymap
            .replace_primary(&app.actions, &addr, key, false)
            .unwrap();
        assert!(dir.path().join("settings.toml").exists(), "{name}");
        app.user_keymap = UserKeymapState::from_path(path, &app.actions);
        if screen == Screen::Agents {
            app.roster.pult.stage.agent = true;
            assert!(super::super::shell_dispatch::personal(&event, &mut app).is_none());
            app.roster.pult.stage.agent = false;
        }
        let _ = shell::handle(&event, &mut app).unwrap();
        match name {
            "workspace.toggle.board" => assert_eq!(app.active, Screen::Worktrees),
            "sidebar.right" => assert_ne!(before, app.worktree_prefs.right_pane_visible),
            "checks" => assert!(app.flash.is_some()),
            "markdown.new" | "markdown.open" => assert!(app.files.captures()),
            _ => assert_ne!(app.roster.pult.stage.status, status, "{name}"),
        }
        assert!(!app.help.open);
    }
}

#[path = "s9a_shortcuts_tests.rs"]
mod s9a_shortcuts_tests;

#[test]
fn board_binding_toggles_both_ways_on_worktrees() {
    use super::super::{Screen, WorkspaceApp, shell, shortcuts_view};
    let dir = tempfile::tempdir().unwrap();
    let mut app = WorkspaceApp::new(Screen::Worktrees, None, dir.path().to_owned(), None, true);
    app.user_keymap = UserKeymapState::from_path(dir.path().join("keymap.toml"), &app.actions);
    let addr = ActionAddr::new("vibe.agents", "workspace.toggle.board").unwrap();
    let key = Key::parse("Ctrl+F8").unwrap();
    app.user_keymap
        .replace_primary(&app.actions, &addr, key, false)
        .unwrap();
    let event = shortcuts_view::event(key).unwrap();
    use crate::commands::tree::tui::settings::ui_prefs::WorktreeViewMode;
    app.worktree_prefs.default_view = WorktreeViewMode::List;
    let _ = shell::handle(&event, &mut app).unwrap();
    assert_eq!(app.worktree_prefs.default_view, WorktreeViewMode::Bricks);
    let _ = shell::handle(&event, &mut app).unwrap();
    assert_eq!(app.worktree_prefs.default_view, WorktreeViewMode::List);
    assert_eq!(app.active, Screen::Worktrees);
}

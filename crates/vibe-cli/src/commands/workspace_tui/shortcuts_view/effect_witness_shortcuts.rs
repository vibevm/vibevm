#![deny(unsafe_code)]
use super::*;
use vibe_actions::Key;

// effect-witness: KEY-EDITOR-COPY-CONTEXT
// effect-witness: KEY-EDITOR-FIND
// effect-witness: KEY-EDITOR-MARKDOWN-PREVIEW
// effect-witness: KEY-EDITOR-NAVIGATE-BACK
// effect-witness: KEY-EDITOR-NAVIGATE-FORWARD
// effect-witness: KEY-EDITOR-NEXT-CHANGE
// effect-witness: KEY-EDITOR-PREV-CHANGE
// effect-witness: KEY-EDITOR-REPLACE
// effect-witness: KEY-EDITOR-SAVE
// effect-witness: KEY-EDITOR-TOGGLE-WORD-WRAP
// effect-witness: KEY-PANES-CLOSE-PANE
// effect-witness: KEY-PANES-EQUALIZE-SIZES
// effect-witness: KEY-PANES-EXPAND-COLLAPSE
// effect-witness: KEY-PANES-FOCUS-NEXT
// effect-witness: KEY-PANES-FOCUS-PREV
// effect-witness: KEY-TABS-NEW-TERMINAL
// effect-witness: KEY-TERMINAL-CLEAR
// effect-witness: KEY-TERMINAL-SEARCH
// effect-witness: KEY-TERMINAL-SEARCH-NEXT
// effect-witness: KEY-TERMINAL-SEARCH-PREV
// effect-witness: KEY-WINDOW-QUIT
// effect-witness: KEY-WORKSPACE-CREATE
// effect-witness: KEY-WORKSPACE-DELETE
// effect-witness: KEY-WORKSPACE-RENAME
// effect-witness: KEY-GLOBAL-EDIT-COPY
// effect-witness: KEY-GLOBAL-EDIT-CUT
// effect-witness: KEY-GLOBAL-EDIT-PASTE
// effect-witness: KEY-GLOBAL-EDIT-REDO
// effect-witness: KEY-GLOBAL-EDIT-SELECT-ALL
// effect-witness: KEY-GLOBAL-EDIT-UNDO
// effect-witness: KEY-GLOBAL-OPEN-SETTINGS
// effect-witness: KEY-GLOBAL-SETTINGS-SEARCH
// effect-witness: KEY-NAV-PALETTE-OPEN
// effect-witness: KEY-NAV-QUICK-OPEN
// effect-witness: KEY-NAV-SEARCH-EVERYTHING
// effect-witness: KEY-NAV-WORKTREE-HISTORY-BACK
// effect-witness: KEY-NAV-WORKTREE-HISTORY-FORWARD
// effect-witness: KEY-NAV-WORKTREE-NEXT
// effect-witness: KEY-NAV-WORKTREE-PREV
// effect-witness: KEY-SIDEBAR-FILE-COPY-PATH
// effect-witness: KEY-SIDEBAR-FILE-COPY-REL-PATH
// effect-witness: KEY-SIDEBAR-FOCUS-WORKSPACE-LIST
// effect-witness: KEY-SIDEBAR-SHOW-EXPLORER
// effect-witness: KEY-SIDEBAR-SHOW-SEARCH
// effect-witness: KEY-SIDEBAR-SHOW-SOURCE-CONTROL
// effect-witness: KEY-EDITOR-TOGGLE-INLINE-DIFF
// effect-witness: KEY-GLOBAL-TOGGLE-QUICK-COMMANDS
// effect-witness: KEY-SIDEBAR-TOGGLE-CHILD-WORKSPACES
// effect-witness: KEY-SIDEBAR-TOGGLE-LEFT
// effect-witness: KEY-TABS-PREV-RECENT
// effect-witness: KEY-TABS-REOPEN-CLOSED
// effect-witness: KEY-TERMINAL-COPY-SELECTION
// effect-witness: KEY-NAV-PALETTE-CLOSE
// effect-witness: KEY-NAV-PALETTE-NAVIGATE
// effect-witness: KEY-GLOBAL-FORM-SUBMIT
#[test]
fn changing_a_shortcut_moves_live_dispatch() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = WorkspaceApp::new(Screen::Settings, None, dir.path().to_owned(), None, true);
    use vibe_settings::schema::register::{Access, inventory};
    for &(id, group, name) in aliases::ACTIONS {
        let mut view = ShortcutsView::new(&app, ShortcutsHost::SettingsPage);
        view.query = id.into();
        view.filter();
        let addr = ActionAddr::new(group, name).unwrap();
        assert!(
            view.rows
                .iter()
                .any(|r| matches!(r,Row::Item(i) if view.entries[*i].addr==addr)),
            "missing {id} {group}"
        );
        let scope = app.actions.registry.get(&addr).unwrap().scope().id;
        let dispatch = |app: &WorkspaceApp, key| {
            let e = event(key).unwrap();
            if group == "core" {
                app.shell_action(&e, false)
            } else {
                app.local_action(&e, scope)
            }
        };
        let a = Key::parse("Ctrl+Alt+F7").unwrap();
        let b = Key::parse("Ctrl+Alt+F8").unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("keymap.toml");
        let settings = dir.path().join("settings.toml");
        let row = inventory().find(|r| r.id == id).unwrap();
        app.user_keymap = user_keymap::UserKeymapState::from_path(path.clone(), &app.actions);
        for (key, other) in [(a, b), (b, a)] {
            let saved = app
                .user_keymap
                .replace_primary(&app.actions, &addr, key, false);
            if row.access == Access::Personal {
                saved.unwrap_or_else(|e| panic!("{id}: {e:?}"));
                // Keep protected actions bound throughout the edit. A primary
                // replacement retains the previous chord as an alternative.
                if key == b {
                    app.user_keymap
                        .remove_binding(&app.actions, &addr, &[a])
                        .unwrap();
                }
                assert_eq!(dispatch(&app, key).as_ref(), Some(&addr), "{id}");
                assert_ne!(dispatch(&app, other).as_ref(), Some(&addr), "{id}");
            } else {
                assert!(saved.is_err(), "{id}");
            }
            app.user_keymap = user_keymap::UserKeymapState::from_path(path.clone(), &app.actions);
            assert!(app.user_keymap.issues().is_empty(), "{id}");
            if row.access == Access::Personal {
                assert_eq!(dispatch(&app, key).as_ref(), Some(&addr), "{id}");
            } else {
                assert_ne!(dispatch(&app, key).as_ref(), Some(&addr), "{id}");
                assert!(
                    !app.user_keymap.is_modified(&addr, &app.actions.keymap),
                    "{id}"
                );
            }
            assert_ne!(dispatch(&app, other).as_ref(), Some(&addr), "{id}");
        }
        if row.access == Access::Personal {
            app.user_keymap
                .replace_primary(&app.actions, &addr, a, false)
                .unwrap();
            app.user_keymap
                .remove_binding(&app.actions, &addr, &[b])
                .unwrap();
            assert!(!path.exists(), "{id}");
            let saved: toml::Table =
                toml::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
            // A new save uses the first personal owner of a shared action.
            let owner = aliases::ACTIONS
                .iter()
                .filter(|&&(_, g, n)| (g, n) == (group, name))
                .find_map(|&(alias, _, _)| {
                    inventory().find(|r| r.id == alias && r.access == Access::Personal)
                })
                .unwrap();
            let leaf = owner
                .key
                .strip_prefix("agents.keybindings.common.")
                .unwrap();
            assert_eq!(
                saved["agents"]["keybindings"]["common"][leaf]
                    .as_str()
                    .unwrap()
                    .split(", ")
                    .next(),
                Some("Ctrl+Alt+F7"),
                "{id}"
            );
            let restarted = user_keymap::UserKeymapState::from_path(path, &app.actions);
            assert_eq!(
                restarted.effective_keymap().primary_label(&addr).as_deref(),
                Some("Ctrl+Alt+F7"),
                "{id}"
            );
        }
    }
}

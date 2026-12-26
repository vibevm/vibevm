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
// effect-witness: KEY-EDITOR-RICH-MD-LINK
// effect-witness: KEY-EDITOR-RICH-MD-STRIKETHROUGH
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
// effect-witness: KEY-SIDEBAR-FILE-DELETE
// effect-witness: KEY-SIDEBAR-FILE-TOGGLE-DOTFILES
// effect-witness: KEY-SIDEBAR-FOCUS-WORKSPACE-LIST
// effect-witness: KEY-SIDEBAR-SHOW-EXPLORER
// effect-witness: KEY-SIDEBAR-SHOW-SEARCH
// effect-witness: KEY-SIDEBAR-SHOW-SOURCE-CONTROL
#[test]
fn changing_a_shortcut_moves_live_dispatch() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = WorkspaceApp::new(Screen::Settings, None, dir.path().to_owned(), None, true);
    let mut failures = Vec::new();
    for &(id, group, name) in aliases::ACTIONS {
        let mut view = ShortcutsView::new(&app, ShortcutsHost::SettingsPage);
        view.query = id.into();
        view.filter();
        let addr = view
            .selected()
            .unwrap_or_else(|| panic!("missing {id}"))
            .addr
            .clone();
        assert_eq!(addr, ActionAddr::new(group, name).unwrap(), "{id}");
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
        app.user_keymap = user_keymap::UserKeymapState::from_path(
            dir.path().join(format!("{id}.toml")),
            &app.actions,
        );
        if let Err(e) = app
            .user_keymap
            .replace_primary(&app.actions, &addr, a, false)
        {
            failures.push(format!("{id}: {e:?}"));
            continue;
        }
        assert_eq!(dispatch(&app, a).as_ref(), Some(&addr), "{id}");
        assert_ne!(dispatch(&app, b).as_ref(), Some(&addr), "{id}");
        app.user_keymap
            .replace_primary(&app.actions, &addr, b, false)
            .unwrap();
        assert_ne!(dispatch(&app, a).as_ref(), Some(&addr), "{id}");
        assert_eq!(dispatch(&app, b).as_ref(), Some(&addr), "{id}");
    }
    assert!(failures.is_empty(), "{failures:?}");
}

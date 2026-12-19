#![deny(unsafe_code)]
use super::*;
#[test]
fn catalogue_gates() {
    let b = WorkspaceActionBundle::build();
    let chords: Vec<_> = b.order.iter().filter(|a| b.is_two_key_chord(a)).collect();
    assert_eq!(chords.len(), 9);
    assert!(
        chords
            .iter()
            .all(|a| a.group() == "vibe.files" && !b.is_rebindable(a))
    );
    for scope in [
        "files",
        "commit",
        "log",
        "worktrees",
        "branches",
        "repos",
        "network",
        "contributions",
        "editor.markdown",
    ] {
        assert!(
            b.registry
                .iter()
                .any(|a| a.scope().id == scope && a.policy() == BindingPolicy::Rebindable),
            "{scope}"
        );
    }
    vibe_actions::gate::legibility(&b.registry).unwrap();
    vibe_actions::gate::reachable(&b.registry).unwrap();
    let conflicts = vibe_actions::gate::no_default_same_scope_conflicts(&b.registry, &b.keymap);
    assert!(conflicts.is_empty(), "{conflicts:?}");
    for a in b.registry.iter() {
        for m in [
            a.presentation().name(),
            a.presentation().description(),
            &a.scope().label,
        ] {
            assert!(b.ru.lookup(m.key()).is_some_and(|s| !s.is_empty()));
        }
    }
}

#[test]
fn every_editor_default_resolves_to_its_command() {
    use crate::commands::tree::tui::ui::editor::keymap::Keymap;
    use ratatui_crossterm::crossterm::event::KeyEvent;
    let b = WorkspaceActionBundle::build();
    for (stroke, cmd) in Keymap::default_editor().bindings() {
        let (addr, resolved) = editor_action(KeyEvent::new(stroke.code, stroke.modifiers)).unwrap();
        assert_eq!(resolved, Some(cmd));
        assert_eq!(
            addr.group(),
            if matches!(
                cmd,
                crate::commands::tree::tui::ui::editor::command::EditorCommand::ToggleWrap | crate::commands::tree::tui::ui::editor::command::EditorCommand::ToggleSpecialChars
            ) {
                "vibe.editor.shell"
            } else {
                "vibe.editor"
            }
        );
        assert_eq!(addr.name(), source::command(cmd).unwrap().0);
        assert!(
            b.keymap
                .bindings_for(&addr)
                .iter()
                .any(|binding| binding.chord == [source::key(stroke)])
        );
    }
}
#[test]
fn live_scope_and_shortcut_discovery() {
    let root = tempfile::tempdir().unwrap();
    let mut app = WorkspaceApp::new(Screen::Projects, None, root.path().into(), None, true);
    let addr = ActionAddr::new("core", "subshell").unwrap();
    let state = |app: &WorkspaceApp| {
        app.actions
            .registry
            .get(&addr)
            .unwrap()
            .evaluate(&WorkspaceActionCtx::live(app))
    };
    let blocked = state(&app);
    assert!(!blocked.enabled && blocked.reason.is_some());
    app.active = Screen::Worktrees;
    assert!(state(&app).enabled);
    let search = ActionAddr::new("core", "search").unwrap();
    let text = app.actions.search_text(&search);
    for word in ["Поиск", "Search", "палитра", "Ctrl+P", "Везде"] {
        assert!(text.contains(word), "{text}");
    }
    assert_eq!(
        app.actions.registry.get(&search).unwrap().policy(),
        BindingPolicy::Protected
    );
    for screen in Screen::ORDER {
        assert_eq!(
            screen_for_scope(scope_for_screen(screen, None)),
            Some(screen)
        );
    }
}

pub(super) const PROTECTED: [(&str, &str); 14] = [
    ("core", "quit"),
    ("core", "back"),
    ("core", "shortcuts"),
    ("core", "screen.settings"),
    ("core", "settings"),
    ("core", "search"),
    ("vibe.tree", "quit"),
    ("vibe.tree", "confirm"),
    ("vibe.tree", "up"),
    ("vibe.tree", "down"),
    ("vibe.prefs", "quit"),
    ("vibe.prefs", "up"),
    ("vibe.prefs", "down"),
    ("vibe.prefs", "page.open"),
];
#[test]
fn exact_protected_actions() {
    let b = WorkspaceActionBundle::build();
    let protected: std::collections::BTreeSet<_> = b
        .order
        .iter()
        .filter(|a| b.registry.get(a).unwrap().policy() == BindingPolicy::Protected)
        .map(|a| (a.group(), a.name()))
        .collect();
    assert_eq!(protected, PROTECTED.into_iter().collect());
}

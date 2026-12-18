use super::*;
#[test]
fn catalogue_gates() {
    let b = WorkspaceActionBundle::build();
    println!("{} actions", b.registry.len());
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
        assert_eq!(addr.group(), "vibe.editor");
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

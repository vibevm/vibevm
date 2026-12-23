#![deny(unsafe_code)]
use super::*;
#[test]
fn catalogue_gates() {
    let b = WorkspaceActionBundle::build();
    assert!(
        b.registry
            .get(&ActionAddr::new("core", "screen.agents").unwrap())
            .is_some()
    );
    for binding in b.keymap.bindings() {
        for key in &binding.chord {
            assert!(
                !matches!(key.code, vibe_actions::KeyCode::Char('`' | 'ё' | '~' | 'Ё'))
                    || binding.addr.group() == "core"
                        && matches!(
                            binding.addr.name(),
                            "agents.next-waiting" | "agents.prev-waiting"
                        ),
                "{}",
                binding.addr
            );
        }
    }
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

#[test]
fn editor_reservations_are_free() {
    let b = WorkspaceActionBundle::build();
    assert!(
        !editor_shell::RESERVED_EDITOR_SHELL_CHORDS
            .iter()
            .any(|(key, _)| *key == "Alt+B")
    );
    for &(key, owner) in editor_shell::RESERVED_EDITOR_SHELL_CHORDS {
        let chord = parse_chord(key).unwrap();
        for addr in &b.order {
            if matches!(
                addr.group(),
                "core" | "vibe.editor.shell" | "vibe.editor" | "vibe.markdown.editor"
            ) {
                assert!(
                    !b.keymap
                        .bindings_for(addr)
                        .iter()
                        .any(|binding| binding.chord == chord),
                    "{addr} claims {key} reserved for {owner}"
                );
            }
        }
    }
}

#[test]
fn innermost_scope_wins_with_fallback() {
    let scopes = [
        "vibe.editor.code_injection",
        "vibe.markdown.editor",
        "vibe.editor.shell",
    ];
    let mut map = Keymap::new();
    let chord = parse_chord("Tab").unwrap();
    for group in scopes.into_iter().rev() {
        let addr = ActionAddr::new(group, "indent").unwrap();
        map.bind(
            chord.clone(),
            addr.clone(),
            Default::default(),
            BUILTIN_DEFAULT_WEIGHT,
        );
        let resolved =
            dispatch::resolve_scope_chain(&scopes, |id| map.resolve(&chord, |a| a.group() == id));
        assert!(matches!(resolved, vibe_actions::Match::Found(found, _) if found == addr));
    }
}

#[test]
fn review_tab_and_popup_are_distinct_remappable_defaults() {
    let b = WorkspaceActionBundle::build();
    for (name, shortcut, ru) in [
        ("tab.review", "Alt+R", "Вкладка «Рецензирование»"),
        ("review.popup", "Alt+Shift+R", "Окно пометки"),
    ] {
        let addr = ActionAddr::new("vibe.editor.shell", name).unwrap();
        let action = b.registry.get(&addr).unwrap();
        assert_eq!(action.policy(), BindingPolicy::Rebindable);
        assert_eq!(b.ru.lookup(action.presentation().name().key()), Some(ru));
        assert!(
            matches!(b.keymap.resolve(&parse_chord(shortcut).unwrap(),|a|a.group()==addr.group()),vibe_actions::Match::Found(found,_) if found==addr)
        );
    }
}

#[test]
fn review_views_and_bases_are_localized() {
    let b = WorkspaceActionBundle::build();
    for (name, ru) in [
        ("review.show.final", "Показ: Итог"),
        ("review.show.review", "Показ: Правки"),
        ("review.show.original", "Показ: Как было"),
        ("review.base.head", "Сравнить с: HEAD"),
        ("review.base.index", "Сравнить с: Индекс"),
        ("review.base.branch", "Сравнить с: Ветка..."),
        ("review.base.revision", "Сравнить с: Ревизия..."),
        ("review.base.history", "Сравнить с: Запись истории..."),
        ("review.base.disk", "Сравнить с: Сохранённое"),
    ] {
        let addr = ActionAddr::new("vibe.editor.shell", name).unwrap();
        let action = b.registry.get(&addr).unwrap();
        assert_eq!(action.policy(), BindingPolicy::Rebindable);
        assert_eq!(b.ru.lookup(action.presentation().name().key()), Some(ru));
    }
}

#[test]
fn review_has_one_reject_action() {
    let b = WorkspaceActionBundle::build();
    let addr = |name| ActionAddr::new("vibe.editor.shell", name).unwrap();
    assert!(b.registry.get(&addr("review.restore")).is_none());
    let reject = b.registry.get(&addr("review.reject")).unwrap();
    let key = reject.presentation().name().key();
    assert_eq!(b.ru.lookup(key), Some("Отклонить"));
}

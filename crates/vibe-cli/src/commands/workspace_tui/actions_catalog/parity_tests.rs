#![deny(unsafe_code)]

use super::*;
use crate::commands::{prefs::tui as prefs, tree::tui as tree, workspace_tui as ws};
use ratatui_crossterm::crossterm::event::{Event, KeyCode as K, KeyEvent, KeyModifiers as M};
use vibe_actions::{Key, KeyCode as Code, KeyModifiers as Mods};

mod commit_aliases;
mod routes;

fn event(key: &Key) -> KeyEvent {
    let mut mods = M::NONE;
    for (flag, terminal) in [
        (Mods::SHIFT, M::SHIFT),
        (Mods::CTRL, M::CONTROL),
        (Mods::ALT, M::ALT),
    ] {
        if key.mods.contains(flag) {
            mods |= terminal;
        }
    }
    let code = match key.code {
        Code::Char(c) => K::Char(c),
        Code::F(n) => K::F(n),
        Code::Space => K::Char(' '),
        Code::Tab => K::Tab,
        Code::BackTab => K::BackTab,
        Code::Enter => K::Enter,
        Code::Esc => K::Esc,
        Code::Backspace => K::Backspace,
        Code::Insert => K::Insert,
        Code::Delete => K::Delete,
        Code::Up => K::Up,
        Code::Down => K::Down,
        Code::Left => K::Left,
        Code::Right => K::Right,
        Code::Home => K::Home,
        Code::End => K::End,
        Code::PageUp => K::PageUp,
        Code::PageDown => K::PageDown,
        other => panic!("not a single terminal key: {other:?}"),
    };
    KeyEvent::new(code, mods)
}

fn keys(b: &WorkspaceActionBundle, group: &str, name: &str) -> Vec<KeyEvent> {
    let addr = ActionAddr::new(group, name).unwrap();
    let bindings = b.keymap.bindings_for(&addr);
    assert!(!bindings.is_empty(), "{addr}");
    bindings
        .iter()
        .map(|binding| {
            assert_eq!(binding.chord.len(), 1);
            event(&binding.chord[0])
        })
        .collect()
}

#[test]
fn every_default_has_metadata_and_round_trips() {
    let b = WorkspaceActionBundle::build();
    assert_eq!(b.order.len(), b.registry.len());
    for addr in &b.order {
        assert_eq!(&ActionAddr::parse(&addr.to_string()).unwrap(), addr);
        let a = b.registry.get(addr).unwrap();
        for msg in [a.presentation().name(), &a.scope().label] {
            assert!(!msg.default_en().trim().is_empty(), "{addr}");
            assert!(
                b.ru.lookup(msg.key()).is_some_and(|s| !s.trim().is_empty()),
                "{addr}"
            );
        }
        let policy = match a.scope().id {
            _ if register_keymap::fixed(addr.group(), addr.name()) => BindingPolicy::ReadOnly,
            _ if super::tests::PROTECTED.contains(&(addr.group(), addr.name())) => {
                BindingPolicy::Protected
            }
            "agents" if matches!(addr.name(), "pane.find.next" | "pane.find.prev") => {
                BindingPolicy::ReadOnly
            }
            "editor.source" if matches!(addr.name(), "copy" | "paste") => BindingPolicy::ReadOnly,
            "editor.markdown" if matches!(addr.name(), "link" | "strike") => {
                BindingPolicy::ReadOnly
            }
            _ if addr.group() == "vibe.files.viewer" && addr.name() == "find" => {
                BindingPolicy::Rebindable
            }
            _ if b.is_two_key_chord(addr) => BindingPolicy::ReadOnly,
            "agents"
            | "files"
            | "files.compare"
            | "commit"
            | "commit.staging"
            | "commit.diff.staging"
            | "commit.tree_diff"
            | "diff"
            | "commit.diff"
            | "commit.shelf"
            | "commit.resolver"
            | "log"
            | "log.branches"
            | "log.reset"
            | "log.rebase"
            | "branches"
            | "branches.snapshot"
            | "worktrees"
            | "repos"
            | "repos.menu"
            | "repos.packages"
            | "contributions"
            | "network"
            | "network.account"
            | "network.spot"
            | "network.torrent"
            | "network.item"
            | "editor.markdown"
            | "everywhere"
            | "everywhere.worktree_tabs"
            | "everywhere.project"
            | "tree"
            | "settings"
            | "settings.keyboard"
            | "editor.shell"
            | "editor.source" => BindingPolicy::Rebindable,
            _ => BindingPolicy::ReadOnly,
        };
        assert_eq!(a.policy(), policy, "{addr}");
        for binding in b.keymap.bindings_for(addr) {
            let chord = &binding.chord;
            assert_eq!(
                &parse_chord(&format_chord(chord)).unwrap()[..],
                &chord[..],
                "{addr}"
            );
            for k in chord.iter().filter(|k| k.code != Code::DoubleShift) {
                assert_eq!(
                    tree::keymap_bridge::event_to_key(&Event::Key(event(k))).as_ref(),
                    Some(k),
                    "{addr}"
                );
            }
            if addr.group() == "vibe.editor" {
                assert_eq!(&editor_action(event(&chord[0])).unwrap().0, addr);
            }
        }
    }
}

#[test]
fn shell_routes_all_aliases_and_opens_search() {
    let root = tempfile::tempdir().unwrap();
    let mut app = WorkspaceApp::new(Screen::Projects, None, root.path().into(), None, true);
    for addr in app.actions.order.iter().filter(|a| a.group() == "core") {
        app.active = if matches!(addr.name(), "screen.branches" | "subtab.worktrees") {
            Screen::Worktrees
        } else if matches!(
            addr.name(),
            "screen.projects" | "screen.bookmarks" | "screen.contributions"
        ) {
            Screen::Projects
        } else if addr.name() == "subshell" {
            Screen::Files
        } else {
            Screen::Tree
        };
        for binding in app.actions.keymap.bindings_for(addr) {
            let key = &binding.chord[0];
            let double = key.code == Code::DoubleShift;
            let input = if double {
                Event::FocusGained
            } else {
                Event::Key(event(key))
            };
            assert_eq!(
                app.shell_action(&input, double).as_ref(),
                Some(addr),
                "{key:?}"
            );
        }
    }
    app.active = Screen::Projects;
    assert!(!app.omni.search.is_open());
    let _ = ws::shell::handle(&Event::Key(KeyEvent::new(K::F(1), M::NONE)), &mut app).unwrap();
    assert!(app.omni.search.is_open());
}

#[test]
fn local_filters_really_capture_input() {
    let root = tempfile::tempdir().unwrap();
    let mut app = WorkspaceApp::new(Screen::Files, None, root.path().into(), None, true);
    let lang = UiLang::En;
    for (screen, group) in [
        (Screen::Files, "files"),
        (Screen::Worktrees, "worktrees"),
        (Screen::Branches, "branches"),
        (Screen::Commit, "commit"),
        (Screen::Log, "log"),
        (Screen::Repos, "repos"),
        (Screen::Network, "network"),
        (Screen::Contribute, "contrib"),
    ] {
        app.active = screen;
        let captured = |a: &WorkspaceApp| match screen {
            Screen::Files => a.files.captures(),
            Screen::Worktrees => a.worktrees.has_blocking_overlay(),
            Screen::Branches => a.branches.captures(),
            Screen::Commit => a.commit.captures(),
            Screen::Log => a.log.captures(),
            Screen::Repos => a.repos.captures_keys(),
            Screen::Network => a.tg.captures_keys(),
            Screen::Contribute => a.contrib.captures_keys(),
            _ => unreachable!(),
        };
        let filter = keys(&app.actions, &format!("vibe.{group}"), "filter")[0];
        assert!(!captured(&app), "{screen:?}");
        for (k, open) in [(filter, true), (KeyEvent::new(K::Esc, M::NONE), false)] {
            match screen {
                Screen::Files => {
                    let _ = app.files.handle(&Event::Key(k), &mut app.dir_cache);
                }
                Screen::Worktrees => {
                    let _ = app.worktree_key(k);
                }
                Screen::Branches => {
                    let _ = app.branches.handle_key(k, false);
                }
                Screen::Commit => {
                    let _ = app.commit.handle(&Event::Key(k), false, lang);
                }
                Screen::Log => {
                    let _ = app.log.handle(&Event::Key(k), false, lang);
                }
                Screen::Repos => {
                    let _ = app.repos.handle(k, lang);
                }
                Screen::Network => {
                    let _ = app.tg.handle(k, lang);
                }
                Screen::Contribute => {
                    let _ = app.contrib.handle(k, lang);
                }
                _ => unreachable!(),
            }
            assert_eq!(captured(&app), open, "{screen:?} {k:?}");
        }
    }
}

#[test]
fn commit_message_diff_and_resolver() {
    use ws::commit::{CommitFocus, CommitScreenState, conflict_resolver::ConflictResolverModal};
    let b = WorkspaceActionBundle::build();
    let mut state = CommitScreenState::default();
    for (id, focus) in [
        ("message", CommitFocus::Message),
        ("back", CommitFocus::Tree),
        ("next", CommitFocus::Diff),
    ] {
        let _ = state.handle(
            &Event::Key(keys(&b, "vibe.commit", id)[0]),
            false,
            UiLang::En,
        );
        assert_eq!(state.focus(), focus);
    }
    let before = state.diff_mode();
    let _ = state.handle(
        &Event::Key(keys(&b, "vibe.commit", "view")[0]),
        false,
        UiLang::En,
    );
    assert_ne!(state.diff_mode(), before);
    let mut resolver =
        ConflictResolverModal::new("file".into(), "ours".into(), "theirs".into(), vec![]);
    for k in keys(&b, "vibe.commit.resolver", "right") {
        let before = resolver.horiz_scroll();
        let _ = resolver.handle_key(k, UiLang::En);
        assert_eq!(resolver.horiz_scroll(), before + 4);
    }
    let _ = resolver.handle_key(keys(&b, "vibe.commit.resolver", "start")[0], UiLang::En);
    assert_eq!(resolver.horiz_scroll(), 0);
}

#[test]
fn editors_route_commands_and_open_menu() {
    use ws::source_editor::{SourceEditor, SourceOverlay};
    let b = WorkspaceActionBundle::build();
    let mut source =
        SourceEditor::from_text("abc", "test.txt", UiLang::En, Default::default(), true);
    let _ = source.handle_key(keys(&b, "vibe.editor", "duplicate.line")[0]);
    assert!(source.is_dirty());
    let _ = source.handle_key(keys(&b, "vibe.editor.shell", "ribbon.menu")[0]);
    assert!(matches!(
        source.overlay,
        Some(SourceOverlay::Menu { selected: 0 })
    ));
    let mut md = tree::ui::MarkdownEditor::new("abc", "test.md", UiLang::En);
    let _ = md.handle_key(keys(&b, "vibe.markdown.editor", "duplicate")[0]);
    assert_eq!(md.value(), "abc\nabc");
    for k in keys(&b, "vibe.markdown.editor", "view") {
        let before = md.mode();
        let _ = md.handle_key(k);
        assert_ne!(before, md.mode());
    }
}

#[test]
fn tree_and_settings_dispatch() {
    use crate::commands::tree::model::{
        Boot, IndexLane, LaneState, PackageTree, Project, SCHEMA_VERSION,
    };
    use vibe_settings::{loader::LayeredRaw, resolver::resolve, schema::Schema};
    let b = WorkspaceActionBundle::build();
    let mut app = tree::state::App::new(PackageTree {
        schema_version: SCHEMA_VERSION,
        generated_at: None,
        tool_version: None,
        project: Project {
            root: ".".into(),
            name: None,
            is_workspace: false,
            self_coord: "g/test".into(),
        },
        roots: vec![],
        packages: vec![],
        boot: Boot {
            renamed_anchors: vec![],
            static_lane_name: "STATIC.md".into(),
            static_md: None,
            index_md: IndexLane {
                present: false,
                state: LaneState::Absent,
                error: None,
                path: Default::default(),
                static_pointer: None,
                entries: vec![],
            },
        },
        in_place_specs: vec![],
        diagnostics: vec![],
    });
    let before = app.display_mode;
    let _ = tree::input::handle(
        &Event::Key(keys(&b, "vibe.tree", "mode.cycle")[0]),
        &mut app,
    )
    .unwrap();
    assert_ne!(app.display_mode, before);
    let schema = Schema::new();
    let values = resolve(
        LayeredRaw::default(),
        &schema,
        Default::default(),
        Default::default(),
    );
    let mut app = prefs::state::PrefsApp::new(values, schema, prefs::state::PrefsCtx::new(true));
    assert!(app.search.is_none());
    let _ =
        prefs::input::handle(&Event::Key(keys(&b, "vibe.prefs", "search")[0]), &mut app).unwrap();
    assert!(app.search.is_some());
}

#[test]
fn intentional_shadows_distinguish_scope_conflicts_from_focus_guards() {
    let b = WorkspaceActionBundle::build();
    for (group, name, key, expected) in [
        ("vibe.repos.packages", "import", "i", &[][..]),
        ("vibe.repos.menu", "share", "s", &[]),
        ("core", "search", "F1", &[]),
        ("core", "commit", "Ctrl+K", &["commit", "editor.markdown"]),
        ("core", "subshell", "Ctrl+O", &["editor.markdown"]),
        ("core", "containing", "Alt+W", &["editor.shell"]),
        ("core", "screen.log", "Alt+4", &["editor.markdown"]),
        (
            "core",
            "screen.worktrees",
            "Alt+5",
            &["editor.markdown", "tree"],
        ),
        ("core", "screen.tree", "Alt+6", &["editor.markdown"]),
        ("core", "screen.network", "Alt+8", &["editor.shell"]),
        (
            "core",
            "next",
            "F4",
            &[
                "branches",
                "commit",
                "editor.markdown",
                "files",
                "files.find",
                "files.viewer",
                "log",
                "worktrees",
            ],
        ),
    ] {
        let addr = ActionAddr::new(group, name).unwrap();
        let chord = parse_chord(key).unwrap();
        assert!(
            b.keymap
                .bindings_for(&addr)
                .iter()
                .any(|v| v.chord == chord),
            "{addr}"
        );
        let conflicts = b.keymap.conflicts_for(
            &b.registry,
            b.registry.get(&addr).unwrap().scope(),
            &chord,
            Some(&addr),
        );
        let mut scopes: Vec<_> = conflicts.iter().map(|c| c.scope_id).collect();
        scopes.sort_unstable();
        assert_eq!(scopes, expected, "{addr}");
        for lang in [UiLang::En, UiLang::Ru] {
            assert!(
                b.shadow_note(&addr, lang).is_some_and(|s| !s.is_empty()),
                "{addr}"
            );
        }
    }
}

#[test]
fn split_shortcuts_have_no_shadow_notes() {
    let b = WorkspaceActionBundle::build();
    for (group, id) in [
        ("vibe.worktrees", "commit.dialog"),
        ("vibe.editor", "delete.line"),
        ("vibe.worktrees", "remove"),
        ("vibe.worktrees", "remove.clean"),
        ("vibe.prefs", "apply"),
        ("vibe.prefs", "keyboard.assistant"),
    ] {
        let addr = ActionAddr::new(group, id).unwrap();
        for lang in [UiLang::En, UiLang::Ru] {
            assert_eq!(b.shadow_note(&addr, lang), None, "{addr}");
        }
    }
}

mod literals;

#[test]
fn shared_diff_defaults_have_no_scope_conflicts() {
    let b = WorkspaceActionBundle::build();
    for addr in &b.order {
        if !matches!(
            (addr.group(), addr.name()),
            ("vibe.diff" | "vibe.commit.diff" | "vibe.files.compare", _)
                | ("vibe.files", "compare.branch" | "compare.revision")
                | ("vibe.branches" | "vibe.log", "compare")
        ) {
            continue;
        }
        let scope = b.registry.get(addr).unwrap().scope();
        for binding in b.keymap.bindings_for(addr) {
            let conflicts = b
                .keymap
                .conflicts_for(&b.registry, scope, &binding.chord, Some(addr));
            assert!(conflicts.is_empty(), "{addr}: {conflicts:?}");
        }
    }
}

#[test]
fn comma_key_is_not_an_alternative_separator() {
    for list in ["Alt+,", "Alt+,,Alt+["] {
        let mut keys = alternatives(list);
        assert_eq!(
            parse_chord(keys.next().unwrap()).unwrap(),
            [Key::char(',').with_mods(Mods::ALT)]
        );
        assert_eq!(keys.next(), list.ends_with('[').then_some("Alt+["));
    }
}

#[test]
fn no_default_editor_shell_cross_scope_conflicts() {
    let b = WorkspaceActionBundle::build();
    for addr in b.order.iter().filter(|a| a.group() == "vibe.editor.shell") {
        for binding in b.keymap.bindings_for(addr) {
            for scope in [SCOPE_MARKDOWN_EDITOR.id, SCOPE_SOURCE_EDITOR.id] {
                assert_eq!(
                    b.keymap
                        .resolve(&binding.chord, |a| b.registry.get(a).unwrap().scope().id
                            == scope),
                    vibe_actions::Match::NoMatch,
                    "{addr} in {scope}"
                );
            }
        }
    }
}

#[test]
fn blame_defaults_are_focus_local() {
    let b = WorkspaceActionBundle::build();
    for (group, key, scope) in [
        ("vibe.editor.shell", "Alt+B", SCOPE_EDITOR_SHELL.id),
        ("vibe.files.viewer", "b", SCOPE_FILES_VIEWER.id),
        ("vibe.diff", "b", SCOPE_DIFF.id),
    ] {
        let addr = ActionAddr::new(group, "blame.toggle").unwrap();
        let action = b.registry.get(&addr).unwrap();
        assert_eq!(
            b.ru.lookup(action.presentation().name().key()),
            Some("Авторство строк")
        );
        let chord = parse_chord(key).unwrap();
        assert!(
            matches!(b.keymap.resolve(&chord,|a| b.registry.get(a).unwrap().scope().id==scope),vibe_actions::Match::Found(found,_) if found==addr)
        );
        let (other, owner, name) = if key == "b" {
            ("log", "vibe.log", "branches")
        } else {
            ("files", "vibe.files", "compare.branch")
        };
        let expected = ActionAddr::new(owner, name).unwrap();
        assert!(
            matches!(b.keymap.resolve(&chord,|a| b.registry.get(a).unwrap().scope().id==other),vibe_actions::Match::Found(found,_) if found==expected)
        );
    }
}

#![deny(unsafe_code)]
use super::{sync::sync_all_screen_keymaps, user_keymap::UserKeymapState, *};
use crate::commands::{
    tree::tui::theme::{PaletteName, Theme, Tier},
    workspace_tui as ws,
};
use std::{fs, path::PathBuf};
fn fixture(screen: Screen) -> (tempfile::TempDir, WorkspaceApp) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("workspace");
    fs::create_dir(&root).unwrap();
    let mut app = WorkspaceApp::new(screen, None, root, None, true);
    app.lang = UiLang::En;
    app.user_keymap = UserKeymapState::default_in_memory(&app.actions);
    sync_all_screen_keymaps(&mut app);
    if screen == Screen::Tree {
        use crate::commands::tree::model::{
            Boot, IndexLane, LaneState, PackageTree, Project, SCHEMA_VERSION,
        };
        app.tree = Some(crate::commands::tree::tui::state::App::new(PackageTree {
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
        }));
    }
    if screen == Screen::Settings {
        ws::settings_screen::activate(&mut app).unwrap();
    }
    (dir, app)
}
fn load(app: &mut WorkspaceApp, bindings: &[(&str, &str)]) {
    let path = app.root.join("keymap.toml");
    let mut data = String::from("schema = 1\n[bindings]\n");
    let mut settings = String::from("[agents.keybindings.common]\n");
    for (addr, key) in bindings {
        if let Some(owners) = register_keymap::OWNERS.get(&format!("action://{addr}")) {
            let leaf = owners[0]
                .key
                .strip_prefix("agents.keybindings.common.")
                .unwrap();
            settings.push_str(&format!("{leaf} = {key:?}\n"));
            continue;
        }
        let keys = key.split(',').collect::<Vec<_>>();
        data.push_str(&format!("\"action://{addr}\" = {keys:?}\n"));
    }
    fs::write(path.with_file_name("settings.toml"), settings).unwrap();
    fs::write(&path, data).unwrap();
    app.user_keymap = UserKeymapState::from_path(path, &app.actions);
    assert!(
        app.user_keymap.issues().is_empty(),
        "{bindings:?}: {:?}",
        app.user_keymap.issues()
    );
    sync_all_screen_keymaps(app);
}
fn send(app: &mut WorkspaceApp, key: &str) {
    let _ = ws::shell::handle(
        &ws::shortcuts_view::event(vibe_actions::Key::parse(key).unwrap()).unwrap(),
        app,
    )
    .unwrap();
}
fn draw(app: &mut WorkspaceApp) -> String {
    ws::snapshot_headless(app, 200, 40, &[]).unwrap()
}
fn captured(app: &WorkspaceApp) -> bool {
    ws::shell_dispatch::captures(app) || app.worktrees.has_blocking_overlay()
}
fn check(screen: Screen, addr: &str, old: &str, stale: &str) {
    let (_dir, mut app) = fixture(screen);
    let before = draw(&mut app);
    assert!(before.contains(stale), "{addr}: {before}");
    load(&mut app, &[(addr, "F12")]);
    let after = draw(&mut app);
    assert!(
        after.contains("F12") && !after.contains(stale),
        "{addr}: {after}"
    );
    send(&mut app, old);
    assert!(!captured(&app), "{addr} still reacts to {old}");
    send(&mut app, "F12");
    assert!(captured(&app), "{addr} ignored F12");
}
macro_rules! screen_tests{($($test:ident,$screen:ident,$addr:literal,$key:literal,$text:literal;)*)=>{$(#[test] fn $test(){check(Screen::$screen,$addr,$key,$text);})*}}
screen_tests! {
 files,Files,"vibe.files/mkdir","F7","F7: Mkdir";
 commit,Commit,"vibe.commit/message","Ctrl+K","Ctrl+K: message";
 log,Log,"vibe.log/filter","/","/: filter";
 branches,Branches,"vibe.branches/menu","F2","F2: actions";
 repos,Repos,"vibe.repos/filter","/","/: Filter";
 network,Network,"vibe.network/filter","/","/: Filter";
 tree,Tree,"vibe.tree/sort","F2","F2: Sort";
}
#[test]
fn contributions() {
    let (_dir, mut app) = fixture(Screen::Contribute);
    assert!(!draw(&mut app).contains("\n/ "));
    send(&mut app, "/");
    assert!(captured(&app));
    assert!(draw(&mut app).contains("\n/ |"));
    send(&mut app, "Esc");
    load(&mut app, &[("vibe.contrib/filter", "F12")]);
    send(&mut app, "/");
    assert!(!captured(&app));
    send(&mut app, "F12");
    assert!(captured(&app));
    let after = draw(&mut app);
    assert!(
        after.contains("\nF12 |") && !after.contains("\n/ "),
        "{after}"
    );
}
#[test]
fn worktrees() {
    let (_dir, mut app) = fixture(Screen::Worktrees);
    load(
        &mut app,
        &[
            ("vibe.worktrees/menu", "F12"),
            ("vibe.worktrees/remove", "Alt+M"),
        ],
    );
    send(&mut app, "F2");
    assert!(!captured(&app));
    send(&mut app, "F12");
    assert!(captured(&app));
    let text = draw(&mut app);
    assert!(
        text.contains("F12") && !text.contains("F2 / F9") && text.contains("Alt+M"),
        "{text}"
    );
}
#[test]
fn header() {
    let (_dir, mut app) = fixture(Screen::Files);
    assert!(draw(&mut app).contains("F10: Quit"));
    load(&mut app, &[("core/search", "F12")]);
    let text = draw(&mut app);
    assert!(text.contains("F12 Search") && !text.contains("F1 Search"));
    assert!(text.contains("F12: Search") && !text.contains("F1: Search"));
    assert!(text.contains("F10: Quit"));
    send(&mut app, "F1");
    assert!(!app.omni.search.is_open());
    send(&mut app, "F12");
    assert!(app.omni.search.is_open());
}
#[test]
fn settings() {
    let (_dir, mut app) = fixture(Screen::Settings);
    assert!(app.settings.as_mut().unwrap().select_search_target(
        crate::commands::prefs::tui::settings::PAGE_KEYBOARD_TERMINAL_KEYS,
        Some(crate::commands::tree::tui::settings::ui_prefs::KEYBOARD_HINT_DISMISSED)
    ));
    load(&mut app, &[("vibe.prefs/focus", "F12")]);
    let text = draw(&mut app);
    assert!(
        text.contains("F12 — pages") && !text.contains("Tab — pages"),
        "{text}"
    );
    let focus = |a: &WorkspaceApp| a.settings.as_ref().unwrap().form_focused;
    let before = focus(&app);
    send(&mut app, "Tab");
    assert_eq!(focus(&app), before);
    send(&mut app, "F12");
    assert_ne!(focus(&app), before);
}
#[test]
fn editors() {
    for (md, addr, old, stale) in [
        (true, "vibe.markdown.editor/view", "F3", "F3["),
        (false, "vibe.editor/find", "F7", "7Find"),
    ] {
        let (_dir, mut app) = fixture(Screen::Files);
        let path = app.root.join(if md { "notes.md" } else { "notes.txt" });
        fs::write(&path, "hello").unwrap();
        assert!(app.install_editor(ws::files_bridge::Origin::Files, path, None, md, false));
        load(&mut app, &[(addr, "F12")]);
        let text = draw(&mut app);
        assert!(text.contains("F12") && !text.contains(stale), "{text}");
        send(&mut app, "F9");
        send(&mut app, "F9");
        for c in (if md { "view" } else { "find" }).chars() {
            send(&mut app, &c.to_string());
        }
        let menu = draw(&mut app);
        assert!(
            menu.lines()
                .any(|r| r.contains("ACT") && r.contains("F12") && !r.contains(old)),
            "{menu}"
        );
        send(&mut app, "Esc");
        assert!(!app.navigation_open() && app.file_edit_open());
        let initial = draw(&mut app);
        send(&mut app, old);
        assert_eq!(initial, draw(&mut app));
        send(&mut app, "F12");
        assert_ne!(initial, draw(&mut app));
    }
}
#[test]
fn captures() {
    let Some(dir) = std::env::var_os("VIBE_W2C_LABELS_CAPTURES").map(PathBuf::from) else {
        return;
    };
    fs::create_dir_all(&dir).unwrap();
    let mut index = String::from(
        "# Live shortcut labels\n\nDefault and keymap.toml overrides: Search F1 → F12, Help ? → Alt+H, Mkdir F7 → Alt+M, Commit Ctrl+S → F7, Amend Alt+M → Alt+B, Commit and Push Ctrl+Shift+K → Alt+P.\n\n",
    );
    for (locale, lang) in [("en", UiLang::En), ("ru", UiLang::Ru)] {
        for (level, tier) in [("T3", Tier::T3), ("T0", Tier::T0)] {
            for (w, h) in [(120, 36), (80, 24)] {
                for (name, screen) in [
                    ("files", Screen::Files),
                    ("menu", Screen::Files),
                    ("commit", Screen::Commit),
                ] {
                    let (_root, mut app) = fixture(screen);
                    app.theme = Theme::new(PaletteName::MisanthropicDark, tier);
                    app.lang = lang;
                    if name == "menu" {
                        send(&mut app, "F9");
                        send(&mut app, "Right");
                    }
                    if screen == Screen::Commit {
                        app.commit.focus_message();
                    }
                    for stage in ["default", "rebound"] {
                        if stage == "rebound" {
                            load(
                                &mut app,
                                &[
                                    ("core/search", "F12"),
                                    ("core/shortcuts", "Alt+H"),
                                    ("vibe.files/mkdir", "Alt+M"),
                                    ("vibe.commit/commit", "F7,Ctrl+Enter"),
                                    ("vibe.commit/amend", "Alt+B"),
                                    ("vibe.commit/push", "Alt+P"),
                                ],
                            );
                        }
                        let raw = ws::snapshot_headless(&mut app, w, h, &[]).unwrap();
                        // Hide only the temporary parent of the named fixture, keeping cell coordinates.
                        let path = app.root.to_string_lossy();
                        let frame = raw.replace(
                            path.as_ref(),
                            &format!("{:<width$}", "workspace", width = path.len()),
                        );
                        assert_eq!(frame.lines().count(), usize::from(h));
                        assert!(frame.lines().all(|l|unicode_width::UnicodeWidthStr::width(l)==usize::from(w)));
                        for leak in [
                            "\x1b",
                            "action://",
                            "/tmp/",
                            "+wtui",
                            "vwt ",
                            "TerminalKeyProbe",
                        ] {
                            assert!(!frame.contains(leak), "{leak}: {frame}");
                        }
                        let file = format!("{name}-{locale}-{level}-{w}x{h}-{stage}.txt");
                        fs::write(dir.join(&file), frame).unwrap();
                        index.push_str(&format!("- [{file}]({file})\n"));
                    }
                }
            }
        }
    }
    fs::write(dir.join("INDEX.md"), index).unwrap();
}

#[test]
fn editor_zen_bindings_and_fallback() {
    for (md, group, scope) in [
        (false, "vibe.editor", &SCOPE_SOURCE_EDITOR),
        (true, "vibe.markdown.editor", &SCOPE_MARKDOWN_EDITOR),
    ] {
        let (_dir, mut app) = fixture(Screen::Files);
        let addr = ActionAddr::new(group, "toggle.zen").unwrap();
        let b = &app.actions;
        assert!(b.is_rebindable(&addr));
        assert!(
            b.keymap
                .conflicts_for(
                    &b.registry,
                    scope,
                    &vibe_actions::parse_chord("F12").unwrap(),
                    Some(&addr)
                )
                .is_empty()
        );
        send(&mut app, "F12");
        assert!(!app.editor_zen());
        let path = app.root.join(if md { "notes.md" } else { "notes.txt" });
        fs::write(&path, "hello").unwrap();
        assert!(app.install_editor(ws::files_bridge::Origin::Files, path, None, md, false));
        let action = format!("{group}/toggle.zen");
        load(&mut app, &[(&action, "Alt+Y")]);
        send(&mut app, "F12");
        assert!(!app.editor_zen());
        send(&mut app, "Alt+Y");
        assert!(app.editor_zen());
        assert!(draw(&mut app).contains("Esc or Alt+Y"));
        send(&mut app, "Esc");
        app.user_keymap.unbind_all(&app.actions, &addr).unwrap();
        for k in ["F12", "Alt+Y"] {
            send(&mut app, k);
            assert!(!app.editor_zen());
        }
        for active in [false, true] {
            send(&mut app, "F9");
            assert!(draw(&mut app).contains("Layout"));
            send(&mut app, "F9");
            for c in "toggle.zen".chars() {
                send(&mut app, &c.to_string());
            }
            let menu = draw(&mut app);
            assert!(
                menu.lines()
                    .any(|r| r.contains("Toggle Editor Zen") && !r.contains("Alt+Y")),
                "{menu}"
            );
            send(&mut app, "Enter");
            assert_eq!(app.editor_zen(), !active);
        }
    }
}

#[test]
fn editor_zen_deadline_geometry_and_escape_stack() {
    use std::time::{Duration, Instant};
    for md in [false, true] {
        for shell in [ws::ShellMode::Full, ws::ShellMode::FullScreen] {
            let (_dir, mut app) = fixture(Screen::Files);
            app.mode = shell;
            let path = app.root.join(if md { "notes.md" } else { "notes.txt" });
            fs::write(&path, "hello").unwrap();
            assert!(app.install_editor(ws::files_bridge::Origin::Files, path, None, md, false));
            if md {
                send(&mut app, "F4");
            }
            let prefs = app.editor_prefs;
            let now = Instant::now();
            app.toggle_editor_zen(now);
            for w in [120, 80, 64] {
                let text = ws::snapshot_headless(&mut app, w, 24, &[]).unwrap();
                assert_eq!(
                    text.lines().position(|row| row.contains("hello")),
                    Some(1),
                    "{text}"
                );
            }
            for ms in [1999, 2000, 2001] {
                assert_eq!(
                    app.expire_zen_hint(now + Duration::from_millis(ms)),
                    ms == 2000
                );
            }
            assert!(app.zen_deadline().is_none());
            assert!(!draw(&mut app).contains("exit Zen"));
            for k in ["F11", "F9", "Esc", "F7", "Esc", "F1", "Esc"] {
                send(&mut app, k);
                assert!(app.editor_zen(), "{k}");
                assert_eq!(app.mode, shell);
            }
            send(&mut app, "Esc");
            assert!(!app.editor_zen());
            assert_eq!(app.mode, shell);
            assert_eq!(app.editor_prefs, prefs);
            if let ws::file_edit_session::SessionEditor::Markdown(e) =
                &app.file_edit.as_ref().unwrap().editor
            {
                assert_eq!(e.mode(), crate::commands::tree::tui::ui::PreviewMode::Split);
            }
            send(&mut app, "Esc");
            assert!(!app.file_edit_open());
        }
    }
}

#[test]
fn f4_keeps_both_editors_open_on_the_same_screen() {
    for md in [false, true] {
        let (_dir, mut app) = fixture(Screen::Files);
        let path = app.root.join(if md { "notes.md" } else { "notes.txt" });
        fs::write(&path, "hello").unwrap();
        assert!(app.install_editor(ws::files_bridge::Origin::Files, path, None, md, false));
        assert_eq!(app.header_target(None, Some("next")), None);
        send(&mut app, "F4");
        assert_eq!(app.active, Screen::Files);
        assert!(app.file_edit_open());
    }
}

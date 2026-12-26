#![deny(unsafe_code)]
use super::{
    user_keymap::{EditError, UserKeymapState},
    *,
};
use crate::commands::{
    prefs::tui::settings::PAGE_KEYBOARD_SHORTCUTS,
    tree::tui::theme::{PaletteName, Theme, Tier},
    workspace_tui as ws,
};
use std::{fs, path::PathBuf};
use vibe_actions::{BindingValidationError, Key};

fn fixture(screen: Screen, source: &str) -> (tempfile::TempDir, WorkspaceApp, PathBuf) {
    let dir = tempfile::Builder::new().prefix("km-").tempdir().unwrap();
    let ws = dir.path().join("workspace");
    fs::create_dir_all(&ws).unwrap();
    let path = ws.join("keymap.toml");
    let mut app = WorkspaceApp::new(screen, None, ws, None, true);
    if !source.is_empty() {
        fs::write(&path, source).unwrap();
    }
    app.user_keymap = UserKeymapState::from_path(path.clone(), &app.actions);
    (dir, app, path)
}
fn addr(group: &str, id: &str) -> ActionAddr {
    ActionAddr::new(group, id).unwrap()
}
fn key(k: &str) -> Key {
    Key::parse(k).unwrap()
}
fn send(app: &mut WorkspaceApp, k: &str) {
    let _ = ws::shell::handle(&ws::shortcuts_view::event(key(k)).unwrap(), app).unwrap();
}
fn replace(app: &mut WorkspaceApp, a: &ActionAddr, k: &str) {
    app.user_keymap
        .replace_primary(&app.actions, a, key(k), false)
        .unwrap();
}
#[test]
fn missing_noop_save_and_lockout() {
    let (_dir, mut app, path) = fixture(Screen::Settings, "");
    assert!(!path.exists());
    assert!(app.user_keymap.issues().is_empty());
    app.user_keymap.reset_all(&app.actions).unwrap();
    for (g, id) in super::tests::PROTECTED {
        let a = addr(g, id);
        assert!(app.actions.is_rebindable(&a));
        let err = app.user_keymap.unbind_all(&app.actions, &a).unwrap_err();
        assert!(matches!(
            err,
            EditError::Validation(BindingValidationError::ProtectedCannotBeEmpty)
        ));
        assert!(err.reason(UiLang::En).contains("at least one"));
        assert!(err.reason(UiLang::Ru).contains("хотя бы одно"));
    }
    assert!(!path.exists());
}
#[test]
fn live_everywhere_search_and_resets() {
    let (_dir, mut app, path) = fixture(Screen::Worktrees, "");
    let a = addr("core", "shortcuts");
    replace(&mut app, &a, "F8");
    send(&mut app, "?");
    assert!(!app.help.open);
    send(&mut app, "F8");
    assert!(app.help.open);
    app.help.modal.set_query("Keyboard Shortcuts");
    replace(&mut app, &a, "F7");
    let frame = ws::snapshot_headless(&mut app, 120, 36, &[]).unwrap();
    assert!(
        frame
            .lines()
            .any(|line| line.contains("Keyboard Shortcuts") && line.contains("F7")),
        "{frame}"
    );
    replace(&mut app, &a, "F8");
    send(&mut app, "Esc");
    assert_eq!(
        ws::shortcuts_view::ShortcutsView::action_entries(&app)
            .into_iter()
            .find(|e| e.addr == a)
            .unwrap()
            .keys,
        "F8"
    );
    assert!(
        ws::quick_actions::items(&app)
            .into_iter()
            .any(|e| e.title == "Keyboard shortcuts" && e.subtitle.starts_with("F8"))
    );
    let mut reloaded = UserKeymapState::from_path(path.clone(), &app.actions);
    assert!(reloaded.is_modified(&a, &app.actions.keymap));
    assert_eq!(
        reloaded.effective_keymap().primary_label(&a).as_deref(),
        Some("F8")
    );
    reloaded
        .add_secondary(&app.actions, &a, key("F7"), false)
        .unwrap();
    reloaded
        .remove_binding(&app.actions, &a, &[key("F8")])
        .unwrap();
    assert_eq!(
        reloaded.effective_keymap().primary_label(&a).as_deref(),
        Some("F7")
    );
    reloaded.reset_one(&app.actions, &a).unwrap();
    assert!(!path.exists());
    app.user_keymap = reloaded;
    send(&mut app, "?");
    assert!(app.help.open);
    replace(&mut app, &a, "F8");
    app.user_keymap.reset_all(&app.actions).unwrap();
    assert!(!path.exists());
}
#[test]
fn live_settings_and_source() {
    let (dir, mut app, _) = fixture(Screen::Settings, "");
    ws::settings_screen::activate(&mut app).unwrap();
    replace(&mut app, &addr("vibe.prefs", "search"), "F7");
    send(&mut app, "/");
    assert!(app.settings.as_ref().unwrap().search.is_none());
    send(&mut app, "F7");
    assert!(app.settings.as_ref().unwrap().search.is_some());
    send(&mut app, "Esc");
    app.active = Screen::Files;
    let path = dir.path().join("sample.txt");
    fs::write(&path, "abc").unwrap();
    assert!(app.install_editor(
        ws::files_bridge::Origin::Files,
        path.clone(),
        None,
        false,
        false
    ));
    replace(&mut app, &addr("vibe.editor", "duplicate.line"), "Ctrl+J");
    send(&mut app, "Ctrl+D");
    send(&mut app, "F2");
    assert_eq!(fs::read_to_string(&path).unwrap(), "abc");
    send(&mut app, "Ctrl+J");
    send(&mut app, "F2");
    assert_eq!(fs::read_to_string(&path).unwrap(), "abc\nabc");
}
#[test]
fn live_tree() {
    let (_dir, mut app, _) = fixture(Screen::Tree, "");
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

    let a = addr("vibe.tree", "mode.cycle");
    let old = app.actions.keymap.bindings_for(&a)[0].chord[0];
    let before = app.tree.as_ref().unwrap().display_mode;
    replace(&mut app, &a, "F7");
    let _ = ws::shell::handle(&ws::shortcuts_view::event(old).unwrap(), &mut app).unwrap();
    assert_eq!(app.tree.as_ref().unwrap().display_mode, before);
    send(&mut app, "F7");
    assert_ne!(app.tree.as_ref().unwrap().display_mode, before);
}
const BROKEN: &str = "schema = 1\n[bindings]\n# shortcuts\nbad = }\n";
#[test]
fn corrupt_recovery_only_on_explicit_save() {
    let (_dir, mut app, path) = fixture(Screen::Settings, BROKEN);
    let bak = path.with_extension("toml.bak");
    assert!(!bak.exists());
    assert_eq!(fs::read_to_string(&path).unwrap(), BROKEN);
    assert_eq!(app.user_keymap.issues()[0].line, Some(4));
    send(&mut app, "?");
    assert!(app.help.open);
    app.user_keymap.reset_all(&app.actions).unwrap();
    assert_eq!(fs::read_to_string(bak).unwrap(), BROKEN);
    assert!(!path.exists());
    assert!(app.user_keymap.issues().is_empty());
}
#[test]
fn preserves_invalid_unknown_and_rejects_stale_saves() {
    let src = r#"schema = 1
[bindings]
"action://future/new" = ["F8"] # preserve
"action://core/zen" = ["Ctrl+Bogus"]
"action://core/next" = 5
"#;
    let (_dir, mut app, path) = fixture(Screen::Worktrees, src);
    assert_eq!(fs::read_to_string(&path).unwrap(), src);
    assert_eq!(
        app.user_keymap.issue_banner(UiLang::En).unwrap(),
        "keymap.toml line 3: unknown action · entry skipped"
    );
    assert_eq!(
        app.user_keymap.issue_banner(UiLang::Ru).unwrap(),
        "keymap.toml, строка 3: неизвестное действие · запись пропущена"
    );
    let issues = app.user_keymap.issues();
    assert_eq!(issues.len(), 3);
    assert!(issues[0].text_en.contains("line 3: unknown action"));
    assert!(issues[0].text_ru.contains("строка 3: неизвестное действие"));
    assert!(
        issues[1]
            .text_en
            .contains("line 4: invalid key 'Ctrl+Bogus'")
    );
    assert!(
        issues[1]
            .text_ru
            .contains("строка 4: неверная клавиша «Ctrl+Bogus»")
    );
    assert_eq!(issues[2].line, Some(5));
    let a = addr("core", "shortcuts");
    replace(&mut app, &a, "F8");
    assert!(fs::read_to_string(&path).unwrap().starts_with(src));
    assert!(!path.with_extension("toml.bak").exists());
    fs::write(&path, "schema = 1").unwrap();
    assert!(matches!(
        app.user_keymap.reset_all(&app.actions),
        Err(EditError::Save(_))
    ));
    assert!(app.user_keymap.is_modified(&a, &app.actions.keymap));
}
#[test]
fn banner_frames() {
    let output = std::env::var_os("VIBE_W2A_CAPTURES").map(PathBuf::from);
    if let Some(dir) = &output {
        fs::create_dir_all(dir).unwrap();
    }
    let mut index = String::from(
        "# Settings → Keyboard → Shortcuts\n\nSyntax error on line 4 of keymap.toml.\n\n",
    );
    for (locale, lang, needle) in [
        ("en", UiLang::En, "keymap.toml line 4"),
        ("ru", UiLang::Ru, "keymap.toml, строка 4"),
    ] {
        for (level, tier) in [("T3", Tier::T3), ("T0", Tier::T0)] {
            let (_dir, mut app, path) = fixture(Screen::Settings, BROKEN);
            let banner = lang.tr(
                "keymap.toml line 4: syntax error · default shortcuts in effect",
                "keymap.toml, строка 4: ошибка синтаксиса · действуют стандартные сочетания",
            );
            assert_eq!(app.user_keymap.issue_banner(lang).unwrap(), banner);
            app.lang = lang;
            app.theme = Theme::new(PaletteName::MisanthropicDark, tier);
            ws::settings_screen::activate(&mut app).unwrap();
            let s = app.settings.as_mut().unwrap();
            s.lang = lang;
            s.theme = Theme::new(PaletteName::MisanthropicDark, tier);
            assert!(s.select_search_target(PAGE_KEYBOARD_SHORTCUTS, None));
            for (w, h) in [(120, 36), (80, 24)] {
                let text = ws::snapshot_headless(&mut app, w, h, &[]).unwrap();
                assert!(text.contains(needle), "{text}");
                assert!(text.contains(banner.split_once(" · ").unwrap().1), "{text}");
                assert!(
                    text.lines()
                        .next()
                        .unwrap()
                        .starts_with(if tier == Tier::T0 {
                            "vibevm >"
                        } else {
                            "vibevm ▸"
                        }),
                    "{text}"
                );
                assert!(
                    text.contains(&format!("{} {}", lang.tr("File:", "Файл:"), path.display())),
                    "{text}"
                );
                assert_eq!(text.lines().count(), h as usize);
                assert!(text.lines().all(|l| l.chars().count() == w as usize));
                for leak in [
                    "\x1b",
                    "action://",
                    "vibe_actions",
                    "vibe_core",
                    "KeyboardAssistant",
                    "TerminalKeyProbe",
                    "+wtui",
                ] {
                    assert!(!text.contains(leak));
                }
                let file = format!("keymap-issue-{locale}-{w}x{h}-{level}.txt");
                index.push_str(&format!("- [{file}]({file})\n"));
                if let Some(dir) = &output {
                    fs::write(dir.join(file), text).unwrap();
                }
            }
            ws::help_modal::open(&mut app);
            assert!(
                ws::snapshot_headless(&mut app, 80, 24, &[])
                    .unwrap()
                    .contains(needle)
            );
        }
    }
    if let Some(dir) = output {
        fs::write(dir.join("INDEX.md"), index).unwrap();
    }
}

#![deny(unsafe_code)]
use super::super::{help_modal, settings_screen, snapshot_headless};
use super::{
    tests::{select, send},
    user_keymap::UserKeymapState,
    *,
};
use crate::commands::{
    prefs::tui::settings::PAGE_KEYBOARD_SHORTCUTS,
    tree::tui::theme::{PaletteName, Tier},
};
use ratatui_crossterm::crossterm::event::MouseEvent;
use std::{fs, path::PathBuf};
use vibe_actions::Key;
fn setup(lang: UiLang, tier: Tier, bad: bool) -> (tempfile::TempDir, WorkspaceApp, PathBuf) {
    let root = tempfile::Builder::new().prefix("km-").tempdir().unwrap();
    let workspace = root.path().join("workspace");
    fs::create_dir(&workspace).unwrap();
    let path = workspace.join("keymap.toml");
    if bad {
        fs::write(
            &path,
            "schema = 1\n[bindings]\n\"action://future/new\" = [\"F8\"]\n",
        )
        .unwrap();
    }
    let mut app = WorkspaceApp::new(Screen::Settings, None, workspace, None, true);
    app.user_keymap = UserKeymapState::from_path(path.clone(), &app.actions);
    app.lang = lang;
    app.theme = Theme::new(PaletteName::MisanthropicDark, tier);
    settings_screen::activate(&mut app).unwrap();
    let s = app.settings.as_mut().unwrap();
    s.lang = lang;
    s.theme = Theme::new(PaletteName::MisanthropicDark, tier);
    assert!(s.select_search_target(PAGE_KEYBOARD_SHORTCUTS, None));
    refresh(&mut app, false);
    (root, app, path)
}
fn fixture() -> (tempfile::TempDir, WorkspaceApp, PathBuf) {
    setup(UiLang::En, Tier::T3, false)
}
fn keys(app: &mut WorkspaceApp, keys: &[&str]) {
    for key in keys {
        send(app, event(Key::parse(key).unwrap()).unwrap());
    }
}
fn addr(group: &str, id: &str) -> ActionAddr {
    ActionAddr::new(group, id).unwrap()
}
fn frame(app: &mut WorkspaceApp) -> String {
    snapshot_headless(app, 120, 36, &[]).unwrap()
}
fn click(app: &mut WorkspaceApp, r: Rect) {
    send(
        app,
        Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: r.x,
            row: r.y,
            modifiers: M::NONE,
        }),
    );
}
fn capture(app: &mut WorkspaceApp, g: &str, id: &str, k: &str) {
    select(&mut app.help.page, g, id);
    keys(app, &["F4", k]);
}
#[test]
fn edit_both_hosts_and_run_from_help() {
    let (_root, mut app, path) = fixture();
    for modal in [false, true] {
        if modal {
            help_modal::open(&mut app);
        }
        let v = if modal {
            &mut app.help.modal
        } else {
            &mut app.help.page
        };
        select(v, "core", "screen.files");
        frame(&mut app);
        let v = if modal {
            &app.help.modal
        } else {
            &app.help.page
        };
        let r = Rect::new(v.table.x, v.table.y + (v.selected - v.offset) as u16, 1, 1);
        click(&mut app, r);
        click(&mut app, r);
        assert!(frame(&mut app).contains("Press new keys"));
        keys(&mut app, &["Esc", "F4"]);
        assert!(frame(&mut app).contains("Press new keys"));
        keys(&mut app, &["Esc", "Enter"]);
        if !modal {
            assert!(app.help.page.editing());
            keys(&mut app, &["Esc"]);
        }
    }
    assert_eq!(app.active, Screen::Files);
    assert!(!path.exists());
}
#[test]
fn live_replace_restart_and_resets() {
    let (_root, mut app, path) = fixture();
    let a = addr("core", "shortcuts");
    capture(&mut app, "core", "shortcuts", "F7");
    assert!(!path.exists());
    keys(&mut app, &["Enter"]);
    assert_eq!(
        fs::read_to_string(&path)
            .unwrap()
            .matches("action://")
            .count(),
        1
    );
    let reloaded = UserKeymapState::from_path(path.clone(), &app.actions);
    assert_eq!(reloaded.effective_keymap().primary_label(&a).unwrap(), "F7");
    keys(&mut app, &["Esc", "?"]);
    assert!(!app.help.open);
    keys(&mut app, &["F7"]);
    assert!(app.help.open);
    select(&mut app.help.modal, "core", "shortcuts");
    keys(&mut app, &["F5"]);
    assert!(!path.exists());
    keys(&mut app, &["F6", "F7", "Enter"]);
    assert_eq!(app.user_keymap.effective_keymap().bindings_for(&a).len(), 2);
    keys(&mut app, &["F7"]);
    assert!(app.help.modal.only_modified);
    assert_eq!(app.help.modal.selected().unwrap().addr, a);
    assert!(frame(&mut app).contains("* ?/F7"));
    keys(&mut app, &["F9", "Esc"]);
    assert!(path.exists());
    keys(&mut app, &["F9", "F5"]);
    assert!(path.exists());
    keys(&mut app, &["Enter"]);
    assert!(path.exists());
    keys(&mut app, &["F9", "Tab", "Enter"]);
    assert!(!path.exists());
    assert!(frame(&mut app).contains("No modified shortcuts"));
    keys(&mut app, &["Alt+M"]);
    select(&mut app.help.modal, "core", "zen");
    keys(&mut app, &["F8"]);
    assert!(
        app.user_keymap
            .effective_keymap()
            .bindings_for(&addr("core", "zen"))
            .is_empty()
    );
}
#[test]
fn hard_conflict_cancel_then_reassign() {
    let (_root, mut app, path) = fixture();
    capture(&mut app, "vibe.prefs", "up", "/");
    let text = frame(&mut app);
    let (name, scope) = app
        .actions
        .label_en_ru(&addr("vibe.prefs", "search"), UiLang::En);
    assert!(
        text.contains(&format!("Already used by {name} ({scope})")),
        "{text}"
    );
    assert!(text.contains("Reassign"));
    keys(&mut app, &["Esc"]);
    assert!(!path.exists());
    keys(&mut app, &["F4", "/", "Enter"]);
    let map = app.user_keymap.effective_keymap();
    assert!(map.bindings_for(&addr("vibe.prefs", "search")).is_empty());
    assert_eq!(map.primary_label(&addr("vibe.prefs", "up")).unwrap(), "/");
}
#[test]
fn shadow_and_separate_screens() {
    let (_root, mut app, path) = fixture();
    capture(&mut app, "vibe.prefs", "search", "?");
    let text = frame(&mut app);
    assert!(
        text.contains("Overlaps with Keyboard Shortcuts (Everywhere)"),
        "{text}"
    );
    let pane = text
        .lines()
        .filter_map(|row| row.split('│').nth(4))
        .map(str::trim)
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        pane.contains("Keyboard Shortcuts takes precedence"),
        "{text}"
    );
    keys(&mut app, &["Esc"]);
    assert!(!path.exists());
    capture(&mut app, "vibe.editor", "duplicate.line", "Ctrl+Alt+A");
    keys(&mut app, &["Enter"]);
    capture(&mut app, "vibe.prefs", "search", "Ctrl+Alt+A");
    let edit::EditDialog::Capture {
        preview: Some(p), ..
    } = app.help.page.dialog.as_ref().unwrap()
    else {
        panic!()
    };
    assert!(p.messages.is_empty());
}
#[test]
fn protected_and_readonly_never_write() {
    let (_root, mut app, path) = fixture();
    select(&mut app.help.page, "core", "quit");
    keys(&mut app, &["F8"]);
    assert!(frame(&mut app).contains("Read-only"));
    keys(&mut app, &["Esc"]);
    for id in ["back", "shortcuts", "screen.settings", "search"] {
        select(&mut app.help.page, "core", id);
        keys(&mut app, &["F8"]);
        let text = frame(&mut app);
        assert!(
            text.contains("must keep a key") || text.contains("(F6)"),
            "{text}"
        );
        keys(&mut app, &["Esc"]);
    }
    capture(&mut app, "core", "zen", "?");
    assert!(frame(&mut app).contains(r#"Key "?" is the only shortcut"#));
    keys(&mut app, &["Enter", "Esc"]);
    select(&mut app.help.page, "vibe.files", "preview");
    for key in ["Enter", "F4", "F6", "F8"] {
        keys(&mut app, &[key]);
        assert!(frame(&mut app).contains("Multi-key chords are read-only"));
        keys(&mut app, &["Esc"]);
    }
    assert!(!path.exists());
}
#[test]
fn sole_key_is_quoted_for_unbind_and_conflict() {
    for lang in [UiLang::En, UiLang::Ru] {
        for tier in [Tier::T0, Tier::T3] {
            let (_root, mut app, path) = setup(lang, tier, false);
            let (id, key) = ("shortcuts", "?");
            let (name, _) = app.actions.label_en_ru(&addr("core", id), lang);
            let expected = match lang {
                UiLang::Ru => format!(
                    "Клавиша «{key}» — единственная клавиша действия «{name}». Сначала добавьте ему другую клавишу (F6)."
                ),
                UiLang::En => format!(
                    r#"Key "{key}" is the only shortcut for "{name}". Add another key first (F6)."#
                ),
            };
            select(&mut app.help.page, "core", id);
            keys(&mut app, &["F8"]);
            let Some(edit::EditDialog::Refusal(msg)) = &app.help.page.dialog else {
                panic!("expected refusal for {id}");
            };
            assert_eq!(msg, &expected);
            let prefix = match lang {
                UiLang::Ru => format!(
                    "! Клавиша «{key}» {}",
                    if tier == Tier::T0 { "-" } else { "—" }
                ),
                UiLang::En => format!(r#"! Key "{key}" is"#),
            };
            assert!(frame(&mut app).contains(&prefix));
            keys(&mut app, &["Esc"]);
            capture(&mut app, "core", "zen", key);
            let Some(edit::EditDialog::Capture {
                preview: Some(p), ..
            }) = &app.help.page.dialog
            else {
                panic!("expected conflict for {key}");
            };
            assert!(
                p.blocked && p.messages.contains(&expected),
                "{:?}",
                p.messages
            );
            keys(&mut app, &["Enter"]);
            assert!(!path.exists());
        }
    }
}
#[test]
fn sole_letter_key_is_quoted() {
    assert_eq!(
        edit::lockout("q", "Quit", UiLang::En),
        r#"Key "q" is the only shortcut for "Quit". Add another key first (F6)."#
    );
    assert_eq!(
        edit::lockout("q", "Выход", UiLang::Ru),
        "Клавиша «q» — единственная клавиша действия «Выход». Сначала добавьте ему другую клавишу (F6)."
    );
}
#[test]
fn text_guard_and_terminal_warning() {
    let (_root, mut app, path) = fixture();
    select(&mut app.help.page, "vibe.editor", "duplicate.line");
    keys(&mut app, &["F4"]);
    for key in ["a", "Space", "Shift+A", "Shift+Space"] {
        keys(&mut app, &[key, "Enter"]);
        assert!(!path.exists());
        assert!(frame(&mut app).contains("Text editor shortcuts require Ctrl or Alt"));
    }
    for key in ["Ctrl+Shift+K", "Ctrl+I"] {
        keys(&mut app, &[key]);
        assert!(frame(&mut app).contains("[P: Terminal Key Probe]"));
        assert!(!path.exists());
    }
    keys(&mut app, &["Ctrl+Alt+A", "Enter"]);
    assert!(path.exists());
    capture(&mut app, "vibe.editor", "duplicate.line", "Ctrl+I");
    keys(&mut app, &["p"]);
    assert!(app.keyboard_modal.is_some());
}

#[test]
fn capture_matrix() {
    let output = std::env::var_os("VIBE_W2B_CAPTURES").map(PathBuf::from);
    if let Some(dir) = &output {
        fs::create_dir_all(dir).unwrap();
    }
    let mut index =
        String::from("# Keyboard shortcuts editor\n\nSettings → Keyboard → Shortcuts\n");
    for state in [
        "banner-entry-skipped",
        "edit-press-new",
        "conflict-hard",
        "conflict-shadow",
        "refusal-lockout",
        "refusal-text-input",
        "refusal-terminal",
        "refusal-readonly",
        "modified-filtered",
        "reset-all-confirm",
    ] {
        index.push_str(&format!("\n## {state}\n\n"));
        for (locale, l) in [("en", UiLang::En), ("ru", UiLang::Ru)] {
            for (level, tier) in [("T3", Tier::T3), ("T0", Tier::T0)] {
                let (_root, mut app, path) = setup(l, tier, state == "banner-entry-skipped");
                let expected = match state {
                    "banner-entry-skipped" => l.tr("entry skipped", "запись пропущена"),
                    "edit-press-new" => {
                        capture(&mut app, "vibe.prefs", "search", "Ctrl+Alt+A");
                        l.tr("Press new keys", "Нажмите новое сочетание")
                    }
                    "conflict-hard" => {
                        capture(&mut app, "vibe.prefs", "up", "/");
                        l.tr("Already used by", "Уже занято")
                    }
                    "conflict-shadow" => {
                        capture(&mut app, "vibe.prefs", "search", "?");
                        l.tr("Overlaps with", "Перекрывается с")
                    }
                    "refusal-lockout" => {
                        select(&mut app.help.page, "core", "shortcuts");
                        keys(&mut app, &["F8"]);
                        l.tr("only shortcut", "единственная клавиша")
                    }
                    "refusal-text-input" => {
                        capture(&mut app, "vibe.editor", "duplicate.line", "a");
                        l.tr("Text editor shortcuts", "В редакторе нужно")
                    }
                    "refusal-terminal" => {
                        capture(&mut app, "vibe.editor", "duplicate.line", "Ctrl+I");
                        l.tr("Terminal Key Probe", "Проверка клавиш терминала")
                    }
                    "refusal-readonly" => {
                        select(&mut app.help.page, "vibe.files", "preview");
                        keys(&mut app, &["F4"]);
                        l.tr("Multi-key chords", "Многоклавишные аккорды")
                    }
                    "modified-filtered" => {
                        capture(&mut app, "vibe.prefs", "search", "Ctrl+Alt+A");
                        keys(&mut app, &["Enter", "F7"]);
                        "* Ctrl+Alt+A"
                    }
                    _ => {
                        capture(&mut app, "vibe.prefs", "search", "Ctrl+Alt+A");
                        keys(&mut app, &["Enter", "F9"]);
                        l.tr("Reset all shortcuts", "Сбросить все сочетания")
                    }
                };
                for (w, h) in [(120, 36), (80, 24)] {
                    let text = snapshot_headless(&mut app, w, h, &[]).unwrap();
                    assert!(text.contains(expected), "{state}: {text}");
                    if state == "banner-entry-skipped" {
                        assert!(text.contains(&path.display().to_string()));
                    }
                    assert!(text.lines().next().unwrap().contains("vibevm"));
                    assert_eq!(text.lines().count(), h as usize);
                    assert!(text.lines().all(|s| s.chars().count() == w as usize));
                    for leak in [
                        "\x1b",
                        "action://",
                        "TerminalKeyProbe",
                        "PROBE_CHORDS",
                        "ActionAddr",
                        "vwt ",
                        "vibe_actions",
                        "vibe_core",
                        ".tmp",
                        "keyboard.",
                    ] {
                        assert!(!text.contains(leak), "{leak}: {text}");
                    }
                    let file = format!("{state}-{locale}-{w}x{h}-{level}.txt");
                    index.push_str(&format!("- [{file}]({file})\n"));
                    if let Some(dir) = &output {
                        fs::write(dir.join(file), text).unwrap();
                    }
                }
            }
        }
    }
    if let Some(dir) = output {
        fs::write(dir.join("INDEX.md"), index).unwrap();
    }
}

#[test]
fn shortcuts_footer_tracks_capture() {
    for lang in [UiLang::En, UiLang::Ru] {
        for tier in [Tier::T3, Tier::T0] {
            let (_root, mut app, _path) = setup(lang, tier, false);
            select(&mut app.help.page, "vibe.prefs", "search");
            for capturing in [false, true] {
                if capturing {
                    keys(&mut app, &["F4"]);
                }
                let text = snapshot_headless(&mut app, 80, 24, &[]).unwrap();
                let footer = text.lines().last().unwrap().trim_end();
                for stale in ["Ctrl+S", "←/→", "q Quit", "q Выход"] {
                    assert!(!footer.contains(stale), "{footer}");
                }
                if capturing {
                    assert_eq!(footer, lang.tr(" Esc Cancel", " Esc Отмена"));
                } else {
                    assert!(footer.contains("F2:"));
                    assert!(footer.contains("F10:"));
                }
            }
        }
    }
}

#[test]
fn conflict_describes_remaining_bindings() {
    let (_root, mut app, _path) = fixture();
    capture(&mut app, "vibe.prefs", "up", "/");
    assert!(frame(&mut app).contains("old action will be left unbound"));
    keys(&mut app, &["Esc"]);
    select(&mut app.help.page, "vibe.prefs", "search");
    keys(&mut app, &["F6", "Ctrl+Alt+A", "Enter"]);
    capture(&mut app, "vibe.prefs", "up", "/");
    let text = frame(&mut app);
    assert!(text.contains("will keep Ctrl+Alt+A"), "{text}");
    assert!(!text.contains("left unbound"));
}
#[test]
fn reset_counts_and_file_consequences() {
    use edit::reset_message;
    for (n, ending) in [
        (1, "изменённое сочетание"),
        (2, "изменённых сочетания"),
        (4, "изменённых сочетания"),
        (5, "изменённых сочетаний"),
        (11, "изменённых сочетаний"),
        (14, "изменённых сочетаний"),
        (21, "изменённое сочетание"),
    ] {
        assert!(reset_message(n, false, UiLang::Ru).contains(&format!("{n} {ending}")));
    }
    for bad in [false, true] {
        let (_root, mut app, path) = setup(UiLang::En, Tier::T3, bad);
        keys(&mut app, &["F9", "Enter"]);
        assert_eq!(path.exists(), bad);
        capture(&mut app, "vibe.prefs", "search", "Ctrl+Alt+A");
        keys(&mut app, &["Enter", "F9"]);
        let text = frame(&mut app);
        assert!(
            text.contains("Reset 1 modified shortcut to defaults?"),
            "{text}"
        );
        assert!(
            text.contains(if bad { "cleared." } else { "deleted." }),
            "{text}"
        );
        keys(&mut app, &["Tab", "Enter"]);
        assert_eq!(path.exists(), bad);
    }
}

#[test]
fn vis2_settings_frames() -> anyhow::Result<()> {
    use crate::commands::prefs::tui::vis2_settings_frames::{export, prepare};
    for (l, t, w, h) in [
        (UiLang::Ru, Tier::T3, 120, 36),
        (UiLang::En, Tier::T3, 120, 36),
        (UiLang::Ru, Tier::T0, 120, 36),
        (UiLang::Ru, Tier::T3, 64, 24),
    ] {
        for i in 1..=7 {
            let (root, mut app, _) = setup(l, t, false);
            if i == 1 {
                capture(&mut app, "vibe.prefs", "search", "Ctrl+Alt+A");
                keys(&mut app, &["Enter", "F9"]);
                assert!(app.help.page.reset_open());
            }
            let s = app.settings.as_mut().unwrap();
            let path = root.path().join("settings.toml");
            fs::write(&path, "vibe.ui.language='ru'\n")?;
            s.bind_paths(
                path,
                root.path().join("repo.toml"),
                root.path().join("local.toml"),
            );
            prepare(s, i);
            s.lang = l;
            s.theme = Theme::new(PaletteName::MisanthropicDark, t);
            let mut b = Buffer::empty(Rect::new(0, 0, w, h));
            super::super::shell::draw(b.area, &mut b, &mut app);
            export(&b, l, t, i)?;
        }
    }
    Ok(())
}

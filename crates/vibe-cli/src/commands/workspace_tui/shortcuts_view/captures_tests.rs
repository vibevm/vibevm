#![deny(unsafe_code)]
use super::super::{help_modal, settings_screen, snapshot_headless};
use super::tests::{find, fixture, select, send};
use super::*;
use crate::commands::{
    prefs::tui::settings::{
        LEGACY_PAGE_APPEARANCE_KEYBOARD, PAGE_KEYBOARD_SHORTCUTS, PAGE_KEYBOARD_TERMINAL_KEYS,
    },
    tree::tui::theme::{PaletteName, Tier},
};
use std::{fs, path::PathBuf};
fn clean(text: &str) {
    for leak in [
        "vwt ",
        "TerminalKeyProbe",
        "KeyboardAssistant",
        "+wtui",
        "\x1b",
    ] {
        assert!(!text.contains(leak), "{leak:?}");
    }
}
#[test]
fn frames_and_public_labels() {
    let output = std::env::var_os("VIBE_SHORTCUTS_CAPTURES").map(PathBuf::from);
    let mut index = String::from(
        "# Keyboard shortcuts\n\nEnglish and Russian, Unicode and ASCII frames. Legacy navigation opens Terminal keys.\n\n",
    );
    for (locale, lang) in [("en", UiLang::En), ("ru", UiLang::Ru)] {
        for (level, tier) in [("T3", Tier::T3), ("T0", Tier::T0)] {
            let (_root, mut app) = fixture(Screen::Worktrees);
            app.lang = lang;
            app.theme = Theme::new(PaletteName::MisanthropicDark, tier);
            help_modal::open(&mut app);
            for e in &app.help.modal.entries {
                clean(&e.name);
                clean(&e.note);
                clean(&e.keys);
                clean(&e.scope);
            }
            for (w, h) in [(120, 36), (80, 24)] {
                let mut record = |case: &str, text: String| {
                    clean(&text);
                    assert_eq!(text.lines().count(), h as usize);
                    for line in text.lines() {
                        assert_eq!(line.chars().count(), w as usize, "{line}");
                    }
                    let file = format!("{case}-{locale}-{w}x{h}-{level}.txt");
                    index.push_str(&format!("- [{file}]({file})\n"));
                    if let Some(dir) = &output {
                        fs::write(dir.join(file), text).unwrap();
                    }
                };
                for (case, q) in [
                    ("empty", ""),
                    ("branch", "branch"),
                    ("ctrl-k", "ctrl+k"),
                    ("delete-ru", "удалить"),
                    ("no-match", "zzzzz"),
                    ("press-keys", ""),
                    ("disabled", "Local Cache"),
                    ("shadow", "ctrl+k"),
                    ("read-only", "ctrl+x"),
                ] {
                    app.active = if case == "read-only" {
                        Screen::Files
                    } else {
                        Screen::Worktrees
                    };
                    help_modal::open(&mut app);
                    find(&mut app.help.modal, q);
                    match case {
                        "press-keys" => send(&mut app, Event::Key(KeyEvent::new(K::Tab, M::NONE))),
                        "disabled" => select(&mut app.help.modal, "core", "cache"),
                        "shadow" => select(&mut app.help.modal, "vibe.worktrees", "commit.dialog"),
                        "read-only" => select(&mut app.help.modal, "vibe.files", "preview"),
                        _ => {}
                    }
                    let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
                    help_modal::draw(buf.area, &mut buf, &mut app);
                    let mut text = String::new();
                    for y in 0..h {
                        for x in 0..w {
                            text.push_str(buf[(x, y)].symbol());
                        }
                        text.push('\n');
                    }
                    record(case, text);
                }
                app.help.open = false;
                app.active = Screen::Settings;
                settings_screen::activate(&mut app).unwrap();
                for (case, id) in [
                    ("settings", PAGE_KEYBOARD_SHORTCUTS),
                    ("legacy", LEGACY_PAGE_APPEARANCE_KEYBOARD),
                ] {
                    if case == "legacy" && level == "T0" {
                        continue;
                    }
                    let s = app.settings.as_mut().unwrap();
                    s.lang = lang;
                    s.theme = Theme::new(PaletteName::MisanthropicDark, tier);
                    assert!(s.select_search_target(id, None));
                    if case == "legacy" {
                        assert_eq!(s.open_page.as_deref(), Some(PAGE_KEYBOARD_TERMINAL_KEYS));
                    }
                    let text = snapshot_headless(&mut app, w, h, &[]).unwrap();
                    record(case, text);
                }
            }
        }
    }
    if let Some(dir) = output {
        fs::write(dir.join("INDEX.md"), index).unwrap();
    }
}

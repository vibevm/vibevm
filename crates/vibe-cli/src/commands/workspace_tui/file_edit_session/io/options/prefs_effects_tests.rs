#![deny(unsafe_code)]
use super::*;
use crate::commands::workspace_tui::prefs_effects_tests::World;

use crate::commands::workspace_tui::{Screen, WorkspaceApp, files_bridge::Origin};
use ratatui_core::{buffer::Buffer, layout::Rect};
use std::{fs, time::Instant};
fn open(w: &World, name: &str, text: &str) -> WorkspaceApp {
    let path = w.0.join(name);
    fs::write(&path, text).unwrap();
    let mut app = WorkspaceApp::new(Screen::Files, None, w.0.clone(), None, true);
    let _ = app.open_editor(Origin::Files, path, None);
    assert!(app.file_edit.is_some());
    app
}
fn frame(w: &World, name: &str, text: &str) -> String {
    let mut app = open(w, name, text);
    let area = Rect::new(0, 0, 120, 28);
    let mut buf = Buffer::empty(area);
    app.draw_edit(area, &mut buf);
    buf.content.iter().map(|c| c.symbol()).collect()
}
fn save(w: &World) -> Vec<u8> {
    let mut app = open(w, "source.rs", "abc");
    app.file_edit
        .as_mut()
        .unwrap()
        .save(false, app.history_sink.as_ref(), app.lang)
        .unwrap();
    fs::read(w.0.join("source.rs")).unwrap()
}
// witness: SET-EDITOR-END-OF-LINE
#[test]
fn endings() {
    World::run(|w| {
        w.set("editor.insert_final_newline", true);
        for (eol, bytes) in [("lf", "abc\n"), ("crlf", "abc\r\n")] {
            w.set("editor.end_of_line", eol);
            assert_eq!(save(&w), bytes.as_bytes());
        }
    })
}
// witness: SET-EDITOR-INSERT-FINAL-NEWLINE
#[test]
fn terminator() {
    World::run(|w| {
        w.set("editor.end_of_line", "lf");
        for (on, bytes) in [(true, "abc\n"), (false, "abc")] {
            w.set("editor.insert_final_newline", on);
            assert_eq!(save(&w), bytes.as_bytes());
        }
    })
}
// witness: SET-EDITOR-MARKDOWN-DEFAULT-VIEW
#[test]
fn markdown() {
    World::run(|w| {
        for (mode, count) in [("Split", 2), ("Reading", 1)] {
            w.set("editor.markdown_default_view", mode);
            assert_eq!(
                frame(&w, "a.md", "# QuasarProbe")
                    .matches("QuasarProbe")
                    .count(),
                count
            );
        }
    })
}
// witness: SET-EDITOR-MINIMAP
#[test]
fn minimap() {
    World::run(|w| {
        let frames = [false, true, false].map(|enabled| {
            w.set("editor.minimap", enabled);
            frame(&w, "a.rs", &"fn example() {}\n".repeat(60))
        });
        assert_ne!(frames[0], frames[1]);
        assert_eq!(frames[0], frames[2]);
    })
}
// witness: SET-EDITOR-WORD-WRAP
#[test]
fn wrap() {
    World::run(|w| {
        for on in [false, true] {
            w.set("editor.word_wrap", on);
            assert_eq!(
                frame(&w, "a.rs", &format!("{}lastword", "word ".repeat(58))).contains("lastword"),
                on
            );
        }
    })
}
// witness: SET-EDITOR-KEYBINDINGS
#[test]
fn binding() {
    World::run(|w| {
        use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
        for (mode, text) in [("vim", "zabc"), ("default", "izabc")] {
            w.set("editor.keybindings", mode);
            let mut app = open(&w, "a.rs", "abc");
            for c in "iz".chars() {
                app.edit_event(
                    &Event::Key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE)),
                    false,
                );
            }
            assert_eq!(app.file_edit.unwrap().editor.stats_rope().to_string(), text);
        }
    })
}
// witness: SET-INPUT-MIDDLE-CLICK-PASTE
#[test]
fn paste() {
    World::run(|w| {
        for (on, text) in [(true, "selectionabc"), (false, "abc")] {
            w.set("middleClickPaste", on);
            let mut app = open(&w, "a.rs", "abc");
            use crate::commands::workspace_tui::clipboard::ClipboardMode;
            use ratatui_crossterm::crossterm::event::{
                KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
            };
            // World captures child stdout, so the desktop selection is never read.
            assert_ne!(ClipboardMode::current(), ClipboardMode::Local);
            let area = Rect::new(0, 0, 120, 28);
            app.draw_edit(area, &mut Buffer::empty(area));
            let session = app.file_edit.as_mut().unwrap();
            session.review_view.options.selection = Some("selection".into());
            let Source(ed) = &session.editor else {
                panic!("expected source editor")
            };
            let rect = ed.last_body_rect;
            assert!(!rect.is_empty());
            let event = Event::Mouse(MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Middle),
                column: rect.x,
                row: rect.y,
                modifiers: KeyModifiers::NONE,
            });
            app.edit_event(&event, false);
            assert_eq!(app.file_edit.unwrap().editor.stats_rope().to_string(), text);
        }
    })
}
fn review(app: &mut WorkspaceApp, base: &str, buffer: &str) {
    let session = app.file_edit.as_mut().unwrap();
    session.compare = Some(session.review_pair(UiLang::En, base, buffer));
    let start = Instant::now();
    while !app.poll_external_editor() {
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::yield_now();
    }
}

// witness: SET-EDITOR-DIFF-SHOW-WHITESPACE
#[test]
fn whitespace() {
    World::run(|w| {
        for on in [true, false] {
            w.set("editor.diff_show_whitespace", on);
            let mut app = open(&w, "a.rs", "abc");
            let (base, buffer) = ("a \tb", "ab\t ");
            review(&mut app, base, buffer);
            let mut pair = app.file_edit.unwrap().compare.unwrap();
            let doc = pair.view.get_mut().document().unwrap();
            assert_eq!(doc.old[0].text, base);
            assert_eq!(doc.new[0].text, buffer);
            assert_eq!(!doc.changes.is_empty(), on);
        }
    })
}

#[test]
fn review_layout() {
    World::run(|w| {
        for (mode, expected) in [
            ("inline", DiffViewMode::Unified),
            ("side-by-side", DiffViewMode::SideBySide),
        ] {
            w.set("editor.diff_default_view", mode);
            for wrap in [false, true] {
                w.set("editor.diff_word_wrap", wrap);
                let mut app = open(&w, "a.rs", "abc");
                let long = "x".repeat(150);
                review(
                    &mut app,
                    &format!("before {long} ENDOLD"),
                    &format!("after {long} ENDNEW"),
                );
                let area = Rect::new(0, 0, 120, 28);
                let mut buf = Buffer::empty(area);
                app.draw_edit(area, &mut buf);
                let rows: Vec<String> = buf
                    .content
                    .chunks(area.width as usize)
                    .map(|row| row.iter().map(|c| c.symbol()).collect())
                    .collect();
                let locate = |needle: &str| {
                    rows.iter()
                        .enumerate()
                        .find_map(|(y, row)| row.find(needle).map(|x| (x, y)))
                        .unwrap_or_else(|| panic!("{needle}: {rows:#?}"))
                };
                let (left, old) = locate("before");
                let (right, new) = locate("after");
                if mode == "inline" {
                    assert!(old < new, "{rows:#?}");
                } else {
                    assert_eq!(old, new, "{rows:#?}");
                    assert!(left < 60 && right >= 60);
                }
                for end in ["ENDOLD", "ENDNEW"] {
                    assert_eq!(rows.iter().any(|row| row.contains(end)), wrap, "{rows:#?}");
                }
                let mut pair = app.file_edit.unwrap().compare.unwrap();
                let prefs = &pair.view.get_mut().prefs;
                // SET-EDITOR-DIFF-DEFAULT-VIEW
                assert_eq!(prefs.view_mode, expected);
                // SET-EDITOR-DIFF-WORD-WRAP
                assert_eq!(prefs.wrap, wrap);
            }
        }
    });
}

// witness: SET-EDITOR-DIFF-COLLAPSE-UNCHANGED
#[test]
fn collapse() {
    World::run(|w| {
        let same = "same\n".repeat(30);
        let [unset, expanded, collapsed] = [None, Some(false), Some(true)].map(|setting| {
            if let Some(on) = setting {
                w.set("editor.diff_collapse_unchanged", on);
            }
            let mut app = open(&w, "a.rs", "abc");
            review(&mut app, &format!("{same}a"), &format!("{same}b"));
            let mut pair = app.file_edit.unwrap().compare.unwrap();
            pair.view.get_mut().projection.rows.len()
        });
        assert_eq!(unset, expanded);
        assert!(expanded > collapsed);
    })
}
// witness: SET-EDITOR-DIFF-FILE-ENCODING
#[test]
fn encoding() {
    World::run(|w| {
        w.set("editor.diff_guess_encoding", false);
        for (label, text) in [("windows1251", "й"), ("windows1252", "é")] {
            w.set("editor.diff_file_encoding", label);
            assert_eq!(
                Options::load(&w.0).revision_text(&[0xe9]).as_deref(),
                Some(text)
            );
        }
    })
}
// witness: SET-EDITOR-DIFF-GUESS-ENCODING
#[test]
fn guess() {
    World::run(|w| {
        w.set("editor.diff_file_encoding", "windows1251");
        let text = [false, true].map(|guess| {
            w.set("editor.diff_guess_encoding", guess);
            Options::load(&w.0).revision_text(b"caf\xe9").unwrap()
        });
        assert_eq!(&*text[0], "cafй");
        assert_eq!(&*text[1], "café");
    })
}

#[test]
fn autosave_deadline() {
    World::run(|w| {
        let pause = |enabled, delay| {
            w.set("editor.auto_save", enabled);
            w.set("editor.auto_save_delay", delay);
            let mut app = open(&w, "a.rs", "abc");
            app.edit_event(&Event::Paste("x".into()), false);
            let session = app.file_edit.as_mut().unwrap();
            let now = Instant::now();
            for ms in [0, 500] {
                session.autosave(
                    now + std::time::Duration::from_millis(ms),
                    false,
                    app.history_sink.as_ref(),
                    app.lang,
                );
            }
            fs::read_to_string(w.0.join("a.rs")).unwrap()
        };
        // SET-EDITOR-AUTO-SAVE
        assert_eq!(pause(false, 250), "abc");
        assert_eq!(pause(true, 250), "xabc");
        // SET-EDITOR-AUTO-SAVE-DELAY
        assert_eq!(pause(true, 1000), "abc");
    });
}
#[test]
fn json_format() {
    World::run(|w| {
        for (on, expected) in [(false, "[1]"), (true, "[\n  1\n]")] {
            w.set("editor.format_on_save", on);
            let mut app = open(&w, "a.json", "[1]");
            app.file_edit
                .as_mut()
                .unwrap()
                .save(false, app.history_sink.as_ref(), app.lang)
                .unwrap();
            // SET-EDITOR-FORMAT-ON-SAVE
            assert_eq!(fs::read_to_string(w.0.join("a.json")).unwrap(), expected);
        }
    });
}
#[test]
fn blame_gutter() {
    World::run(|w| {
        w.git(&["init", "-q"]);
        fs::write(w.0.join("a.rs"), "fn example() {}\n").unwrap();
        w.git(&["add", "a.rs"]);
        w.git(&[
            "-c",
            "user.name=Aster",
            "-c",
            "user.email=test@example.org",
            "commit",
            "-qm",
            "fixture",
        ]);
        for show in [true, false] {
            w.set("editor.inline_blame", show);
            let mut app = open(&w, "a.rs", "fn example() {}\n");
            let start = Instant::now();
            loop {
                app.sync_blame();
                if !app.blame.pending() {
                    break;
                }
                assert!(start.elapsed() < Duration::from_secs(5));
                std::thread::yield_now();
            }
            let area = Rect::new(0, 0, 160, 28);
            let mut buf = Buffer::empty(area);
            app.draw_edit(area, &mut buf);
            let text: String = buf.content.iter().map(|c| c.symbol()).collect();
            assert!(text.contains("example"), "{text}");
            // SET-EDITOR-INLINE-BLAME
            assert_eq!(text.contains("Aster"), show, "{text}");
        }
    });
}

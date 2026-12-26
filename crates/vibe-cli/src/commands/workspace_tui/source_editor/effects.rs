#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::ui::diff::DiffLayout;
use crate::commands::workspace_tui::prefs_effects_tests::World;
use ratatui_crossterm::crossterm::event::{KeyEvent, KeyModifiers};
use std::time::Duration;

fn with_file<T>(
    settings: &str,
    name: &str,
    text: &str,
    observe: impl FnOnce(&mut WorkspaceApp, &std::path::Path) -> T,
) -> T {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::create_dir(root.join(".vibe")).unwrap();
    fs::write(
        root.join(".vibe/settings.local.toml"),
        format!("[agents.editor]\n{settings}"),
    )
    .unwrap();
    open_file(root, name, text, observe)
}
fn open_file<T>(
    root: &std::path::Path,
    name: &str,
    text: &str,
    observe: impl FnOnce(&mut WorkspaceApp, &std::path::Path) -> T,
) -> T {
    let path = root.join(name);
    fs::write(&path, text).unwrap();
    let mut app = WorkspaceApp::new(Screen::Files, None, root.into(), None, true);
    let _ = app.open_editor(Origin::Files, path.clone(), None);
    assert!(app.file_edit.is_some());
    observe(&mut app, &path)
}
fn saved(settings: &str, text: &str) -> String {
    with_file(settings, "a.json", text, |app, path| {
        app.file_edit
            .as_mut()
            .unwrap()
            .save(false, app.history_sink.as_ref(), app.lang)
            .unwrap();
        fs::read_to_string(path).unwrap()
    })
}
#[test]
// effect-witness: SET-EDITOR-END-OF-LINE
fn saved_line_ending() {
    assert_eq!(saved("end_of_line='lf'", "1\n"), "1\n");
    assert_eq!(saved("end_of_line='crlf'", "1\n"), "1\n");
}
#[test]
// effect-witness: SET-EDITOR-INSERT-FINAL-NEWLINE
fn saved_terminator() {
    assert_eq!(saved("insert_final_newline=false", "1"), "1");
    assert_eq!(saved("insert_final_newline=true", "1"), "1\n");
}
#[test]
// effect-witness: SET-EDITOR-FORMAT-ON-SAVE
fn formatted_json() {
    World::run(|w| {
        for (enabled, expected) in [(false, "[1]"), (true, "[\n  1\n]")] {
            w.set("editor.format_on_save", enabled);
            open_file(&w.0, "a.json", "[1]", |app, path| {
                app.file_edit
                    .as_mut()
                    .unwrap()
                    .save(false, app.history_sink.as_ref(), app.lang)
                    .unwrap();
                assert_eq!(fs::read_to_string(path).unwrap(), expected);
            });
        }
    });
}
fn after_pause(enabled: bool, delay: u64) -> String {
    with_file(
        &format!("auto_save={enabled}\nauto_save_delay={delay}"),
        "a.rs",
        "abc",
        |app, path| {
            app.edit_event(&Event::Paste("x".into()), false);
            let session = app.file_edit.as_mut().unwrap();
            let now = Instant::now();
            for (ms, busy) in [(0, false), (400, true), (500, false)] {
                session.autosave(
                    now + Duration::from_millis(ms),
                    busy,
                    app.history_sink.as_ref(),
                    app.lang,
                );
                if busy {
                    assert_eq!(fs::read_to_string(path).unwrap(), "abc");
                }
            }
            fs::read_to_string(path).unwrap()
        },
    )
}
#[test]
// effect-witness: SET-EDITOR-AUTO-SAVE
fn automatic_write() {
    assert_eq!(after_pause(false, 250), "abc");
    assert_eq!(after_pause(true, 250), "xabc");
}
#[test]
// effect-witness: SET-EDITOR-AUTO-SAVE-DELAY
fn delayed_write() {
    assert_eq!(after_pause(true, 250), "xabc");
    assert_eq!(after_pause(true, 1000), "abc");
}
fn frame(settings: &str, name: &str, text: &str) -> String {
    with_file(settings, name, text, |app, _| {
        let area = Rect::new(0, 0, 120, 28);
        let mut b = Buffer::empty(area);
        app.draw_edit(area, &mut b);
        b.content.iter().map(|c| c.symbol()).collect()
    })
}
#[test]
// effect-witness: SET-EDITOR-MARKDOWN-DEFAULT-VIEW
fn markdown_preview() {
    let view = |mode| {
        frame(
            &format!("markdown_default_view='{mode}'"),
            "a.md",
            "# QuasarProbe",
        )
        .matches("QuasarProbe")
        .count()
    };
    assert_eq!(view("source"), 1);
    assert_eq!(view("split"), 2);
    assert_eq!(view("Split"), 2);
    assert_eq!(view("Reading"), 1);
}
#[test]
// effect-witness: SET-EDITOR-MINIMAP
fn minimap_render() {
    let view = |on| {
        frame(
            &format!("minimap={on}"),
            "a.rs",
            &"fn example() {}\n".repeat(60),
        )
    };
    assert_ne!(view(true), view(false));
}
#[test]
// effect-witness: SET-EDITOR-WORD-WRAP
fn wrap_render() {
    let view = |on| {
        frame(
            &format!("word_wrap={on}"),
            "a.rs",
            &format!("{}lastword", "word ".repeat(58)),
        )
        .contains("lastword")
    };
    assert!(!view(false));
    assert!(view(true));
}
fn blame(settings: &str, key: bool) -> bool {
    with_file(settings, "a.rs", "abc", |app, _| {
        if key {
            app.edit_event(
                &Event::Key(KeyEvent::new(K::F(8), KeyModifiers::ALT)),
                false,
            );
        }
        app.file_edit.as_ref().unwrap().blame_visible()
    })
}
#[test]
// effect-witness: SET-EDITOR-INLINE-BLAME
fn blame_gutter() {
    assert!(!blame("inline_blame=false", false));
    assert!(blame("inline_blame=true", false));
}
#[test]
// effect-witness: SET-EDITOR-KEYBINDINGS
fn bound_blame() {
    assert!(!blame("keybindings={'Alt+F7'='blame.toggle'}", true));
    assert!(blame("keybindings={'Alt+F8'='blame.toggle'}", true));
}
#[test]
// effect-witness: SET-EDITOR-DIFF-DEFAULT-VIEW
fn split_layout() {
    let split = |mode| {
        with_file(
            &format!("diff_default_view='{mode}'"),
            "a.rs",
            "abc",
            |app, _| {
                let prefs = app
                    .file_edit
                    .as_ref()
                    .unwrap()
                    .review_view
                    .options
                    .diff_prefs();
                DiffLayout::for_width(160, prefs.view_mode).split()
            },
        )
    };
    assert!(!split("inline"));
    assert!(split("split"));
}
#[test]
// effect-witness: SET-EDITOR-DIFF-SHOW-WHITESPACE
fn diff_snapshot() {
    let bytes = |on| {
        with_file(
            &format!("diff_show_whitespace={on}"),
            "a.rs",
            "abc",
            |app, _| {
                let o = &app.file_edit.as_ref().unwrap().review_view.options;
                use crate::commands::tree::tui::ui::diff::WhitespaceMode;
                assert_eq!(
                    o.diff_prefs().whitespace,
                    if on {
                        WhitespaceMode::None
                    } else {
                        WhitespaceMode::All
                    }
                );
                o.diff_bytes("a b")
            },
        )
    };
    assert_eq!(&*bytes(false), b"a b");
    assert_eq!(&*bytes(true), b"a b");
}
#[test]
// effect-witness: SET-INPUT-MIDDLE-CLICK-PASTE
fn primary_selection() {
    let paste = |on| {
        with_file("", "a.rs", "abc", |app, _| {
            let mut raw = vibe_settings::loader::LayeredRaw::new();
            raw.l1 = format!("[agents]\nmiddleClickPaste={on}").parse().unwrap();
            let options = Options::resolve(&raw).unwrap();
            if let Some(event) = options.paste(|| Some("selection".into())) {
                app.edit_event(&event, false);
            }
            app.file_edit
                .as_ref()
                .unwrap()
                .editor
                .stats_rope()
                .to_string()
        })
    };
    assert_eq!(paste(false), "abc");
    assert_eq!(paste(true), "selectionabc");
}

#[test]
// effect-witness: SET-EDITOR-DIFF-COLLAPSE-UNCHANGED
fn folded_review_rows() {
    let rows = |collapse| {
        with_file(
            &format!("diff_collapse_unchanged={collapse}"),
            "a.rs",
            "abc",
            |app, _| {
                let side = |last: &str| file_manager::DiffSideSpec::Snapshot {
                    label: "snapshot".into(),
                    bytes: Arc::from(format!("{}{last}", "same\n".repeat(30)).into_bytes()),
                };
                app.file_edit.as_mut().unwrap().compare = Some(
                    file_manager::PairViewer::start_pair(side("a"), side("b"), Default::default()),
                );
                let start = Instant::now();
                while !app.poll_external_editor() {
                    assert!(start.elapsed() < Duration::from_secs(5));
                    std::thread::yield_now();
                }
                app.file_edit
                    .as_mut()
                    .unwrap()
                    .compare
                    .as_mut()
                    .unwrap()
                    .view
                    .get_mut()
                    .projection
                    .rows
                    .len()
            },
        )
    };
    assert!(rows(false) > rows(true));
}

fn revision(settings: &str) -> String {
    with_file(settings, "a.rs", "abc", |app, _| {
        app.file_edit
            .as_ref()
            .unwrap()
            .review_view
            .options
            .revision_text("é".as_bytes())
            .unwrap()
            .to_string()
    })
}
#[test]
// effect-witness: SET-EDITOR-DIFF-FILE-ENCODING
fn revision_encoding() {
    assert_eq!(revision("diff_file_encoding=\"windows-1252\""), "é");
    assert_eq!(revision("diff_file_encoding=\"utf-8\""), "é");
}
#[test]
// effect-witness: SET-EDITOR-DIFF-GUESS-ENCODING
fn detect_revision_encoding() {
    let decode = |guess| {
        revision(&format!(
            "diff_file_encoding=\"windows-1252\"\ndiff_guess_encoding={guess}"
        ))
    };
    assert_eq!(decode(false), "é");
    assert_eq!(decode(true), "é");
}

#[test]
fn saved_eol_preserves_crlf_and_undo() {
    assert_eq!(saved("end_of_line=\"lf\"", "1\r\n"), "1\r\n");
    with_file(
        "end_of_line=\"crlf\"\ninsert_final_newline=true",
        "a.rs",
        "abc",
        |app, path| {
            let session = app.file_edit.as_mut().unwrap();
            let Source(ed) = &session.editor else {
                panic!()
            };
            let before = ed.document().undo_len();
            session
                .save(false, app.history_sink.as_ref(), app.lang)
                .unwrap();
            let Source(ed) = &session.editor else {
                panic!()
            };
            assert_eq!(ed.document().undo_len(), before);
            assert_eq!(fs::read(path).unwrap(), b"abc\r\n");
        },
    );
}
#[test]
fn vim_insert_and_escape() {
    with_file("keybindings=\"vim\"", "a.rs", "abc", |app, _| {
        for code in [K::Char('i'), K::Char('z'), K::Esc, K::Char('l')] {
            app.edit_event(&Event::Key(KeyEvent::new(code, KeyModifiers::NONE)), false);
        }
        assert_eq!(
            app.file_edit
                .as_ref()
                .unwrap()
                .editor
                .stats_rope()
                .to_string(),
            "zabc"
        );
    });
}
#[cfg(unix)]
#[test]
// effect-witness: SET-REPO-EDITOR-FORMATTER
fn formatter_requires_exact_text() {
    use crate::{
        cli::{AgentModeArg, PrefsArgs, PrefsSetArgs, PrefsSubcommand},
        commands::prefs,
        output,
    };
    World::run(|w| {
        w.set("editor.format_on_save", true);
        for (command, expected) in [("tr a-z A-Z", b"ABC"), ("tr abc xyz", b"xyz")] {
            let args = PrefsSetArgs {
                key: "agents.repo.editor_formatter".into(),
                value: format!("{{command='{command}',globs=['*.rs']}}"),
                layer: Some("L3".into()),
                path: w.0.clone(),
            };
            let ctx = output::Context::from_flags(true, false, None, false, AgentModeArg::Auto);
            prefs::run(
                &ctx,
                PrefsArgs {
                    command: Some(PrefsSubcommand::Set(args)),
                },
                true,
            )
            .unwrap();
            open_file(&w.0, "a.rs", "abc", |app, path| {
                let save = |app: &mut WorkspaceApp| {
                    app.file_edit
                        .as_mut()
                        .unwrap()
                        .save(false, app.history_sink.as_ref(), app.lang)
                };
                save(app).unwrap();
                assert!(
                    app.file_edit
                        .as_ref()
                        .unwrap()
                        .shell
                        .notice
                        .as_deref()
                        .unwrap()
                        .starts_with(app.lang.tr(
                            "Not formatted: command not trusted · View",
                            "Не отформатировано: команда не доверена · Посмотреть"
                        ))
                );
                assert_eq!(fs::read(path).unwrap(), b"abc");
                for code in command.chars().map(K::Char).chain([K::Enter]) {
                    app.edit_event(&Event::Key(KeyEvent::new(code, KeyModifiers::NONE)), false);
                }
                save(app).unwrap();
                assert_eq!(fs::read(path).unwrap(), expected);
            });
        }
    });
}

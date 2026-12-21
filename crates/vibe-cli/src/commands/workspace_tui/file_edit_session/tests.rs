#![deny(unsafe_code)]

use super::*;
use file_manager::FileManagerAction as A;
use ratatui_crossterm::crossterm::event::{KeyEvent, KeyModifiers as M};
#[test]
fn polish_01_file_edit_frameless_split_keeps_filename_and_word_status() -> Result<()> {
    for (name, visible) in [
        ("README.md", "README.md"),
        (
            "very_long_filename_exceeding_split_column_width_limit_here.md",
            "very_long_filename_exceeding_s…",
        ),
    ] {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path().to_owned();
        let path = root.join(name);
        fs::write(&path, "# Title")?;
        let mut a = WorkspaceApp::new(Screen::Files, None, root.clone(), None, true);
        a.theme = crate::commands::tree::tui::theme::Theme::new(
            crate::commands::tree::tui::theme::PaletteName::MisanthropicDark,
            crate::commands::tree::tui::theme::Tier::T3,
        );
        a.files.visible_probe_requests(&mut a.prober);
        a.files.apply_probe_updates(
            dir_prober::ProbeOwner::FilesLeft,
            dir_prober::Update::Files(vec![(path, false)], false),
        );
        let f4 = Event::Key(KeyEvent::new(K::F(4), M::NONE));
        let _ = shell::handle(&f4, &mut a)?;
        let _ = shell::handle(&f4, &mut a)?;
        let area = Rect::new(0, 0, 100, 16);
        let mut b = Buffer::empty(area);
        a.draw_edit(area, &mut b);
        let row = |y| (0..100).map(|x| b[(x, y)].symbol()).collect::<String>();
        assert!(row(0).contains(visible), "{}", row(0));
        assert!((1..14).all(|y| !row(y).contains(['╔', '╗', '╦', '╚', '╝', '┌', '┐'])));
        assert_eq!(
            (1..14)
                .map(|y| row(y).matches("Title").count())
                .sum::<usize>(),
            2
        );
        // The Markdown heading marker is punctuation, not a second word.
        assert!(row(14).contains("Words: 1 "), "{}", row(14));
        assert!(row(14).contains("◂ 78 (42) ▸"), "{}", row(14));
    }
    Ok(())
}
#[test]
fn save_and_close_rechecks_pending_and_existing_targets() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().to_owned();
    let path = root.join("new.MARKDOWN");
    let mut a = WorkspaceApp::new(Screen::Files, None, root.clone(), None, true);
    let key = |k| Event::Key(KeyEvent::new(k, M::NONE));
    let _ = a.open_editor(Origin::Files, path.clone(), None);
    a.edit_event(&key(K::Char('x')), false);
    a.edit_event(&key(K::Esc), false);
    a.edit_event(&key(K::Char('s')), true);
    assert!(a.file_edit_is_dirty() && !path.exists());
    fs::write(&path, "external")?;
    a.edit_event(&key(K::F(2)), false);
    assert!(a.file_edit_is_dirty());
    assert_eq!(fs::read_to_string(&path)?, "external");
    fs::remove_file(&path)?;
    a.edit_event(&key(K::F(10)), false);
    a.edit_event(&key(K::Char('s')), false);
    assert!(!a.file_edit_open());
    assert_eq!(fs::read_to_string(&path)?, "x");
    fs::write(&path, "\u{feff}one\r\ntwo")?;
    let _ = a.open_editor(Origin::Files, path.clone(), Some(2));
    for k in [K::End, K::Char('!'), K::F(2)] {
        a.edit_event(&key(k), false);
    }
    assert_eq!(fs::read_to_string(&path)?, "\u{feff}one\r\ntwo!");
    fs::write(&path, "changed")?;
    a.edit_event(&key(K::Char('?')), false);
    a.edit_event(&key(K::F(2)), false);
    assert!(a.file_edit_is_dirty());
    assert_eq!(fs::read_to_string(&path)?, "changed");
    #[cfg(unix)]
    {
        let link = root.join("link");
        std::os::unix::fs::symlink(&root, &link)?;
        assert!(write_printwd_file(&link.join("pwd"), &root).is_err());
    }
    Ok(())
}
#[test]
fn f4_on_markdown_opens_builtin_editor_saves_atomically_and_guards_dirty_close() -> Result<()> {
    let (l, r) = (tempfile::tempdir()?, tempfile::tempdir()?);
    let (left, right) = (l.path().to_owned(), r.path().to_owned());
    let path = left.join("notes.md");
    let initial = "# Title\r\nbody\r\n";
    let saved = "# Title!\r\nbody\r\n";
    fs::write(&path, initial)?;
    let mut a = WorkspaceApp::new(Screen::Files, None, left.clone(), None, true);
    a.files = FileManagerWidget::new(FileManagerMode::DualPane, left.clone(), Some(right.clone()));
    a.files.visible_probe_requests(&mut a.prober);
    a.files.apply_probe_updates(
        dir_prober::ProbeOwner::FilesLeft,
        dir_prober::Update::Files(vec![(path.clone(), false)], false),
    );
    let key = |k| Event::Key(KeyEvent::new(k, M::NONE));
    let ctrl = |c| Event::Key(KeyEvent::new(K::Char(c), M::CONTROL));
    let f4 = key(K::F(4));
    assert!(matches!(shell::handle(&f4, &mut a)?, Control::Changed));
    assert!(a.file_edit_open());
    let _ = shell::handle(&key(K::Esc), &mut a)?;
    a.files.set_prefer_external_md(true);
    let _ = shell::handle(&f4, &mut a)?;
    assert!(matches!(a.foreground.take(),Some(ForegroundRequest::Editor(p)) if p==path));
    a.files.set_prefer_external_md(false);
    for e in [f4, key(K::End), key(K::Char('!'))] {
        let _ = shell::handle(&e, &mut a)?;
    }
    a.edit_event(&key(K::F(2)), true);
    assert!(a.file_edit_is_dirty());
    assert_eq!(fs::read_to_string(&path)?, initial);
    let _ = shell::handle(&key(K::F(2)), &mut a)?;
    assert!(a.file_edit_open() && !a.file_edit_is_dirty());
    assert_eq!(fs::read_to_string(&path)?, saved);
    let _ = shell::handle(&Event::Paste("line1\r\nline2".into()), &mut a)?;
    for e in [key(K::F(1)), ctrl('p')] {
        let _ = shell::handle(&e, &mut a)?;
        assert!(a.navigation_open());
        let _ = shell::handle(&key(K::Esc), &mut a)?;
    }
    let _ = shell::handle(&key(K::F(10)), &mut a)?;
    assert_eq!(a.file_edit.as_ref().unwrap().prompt, Some(2));
    let _ = shell::handle(&key(K::Enter), &mut a)?;
    assert!(a.file_edit_is_dirty());
    for k in [K::F(10), K::Left, K::Enter] {
        let _ = shell::handle(&key(k), &mut a)?;
    }
    assert!(!a.file_edit_open());
    assert_eq!(fs::read_to_string(&path)?, saved);
    for e in [key(K::F(9)), key(K::Esc), key(K::Tab), ctrl('o')] {
        let _ = shell::handle(&e, &mut a)?;
        assert_eq!(a.active, Screen::Files);
    }
    assert_eq!(a.active_files_cwd(), right);
    assert!(matches!(a.foreground.take(),Some(ForegroundRequest::Subshell(p)) if p==right));
    let out = left.join("pwd");
    write_printwd_file(&out, &a.active_files_cwd())?;
    assert_eq!(fs::read_to_string(&out)?, format!("{}\n", right.display()));
    #[cfg(unix)]
    {
        let link = left.join("link");
        std::os::unix::fs::symlink(&out, &link)?;
        assert!(write_printwd_file(&link, &left).is_err());
    }
    a.active = Screen::Worktrees;
    a.worktree_prefs.right_pane_visible = true;
    a.worktrees.seed_test_checkout(left.clone());
    let area = Rect::new(0, 0, 120, 36);
    shell::draw(area, &mut Buffer::empty(area), &mut a);
    a.set_embedded_focus(true);
    assert!(a.embedded_focused());
    let _ = a.dispatch_file_action_with(Origin::Embedded, Some(A::EditFile(path, None)), false);
    assert!(a.file_edit_open());
    let _ = shell::handle(&key(K::F(10)), &mut a)?;
    assert!(!a.file_edit_open() && a.embedded_focused() && a.active == Screen::Worktrees);
    let new = left.join("new.md");
    for busy in [true, false] {
        if !busy {
            a.purpose = Purpose::SelectWorktree {
                originating_common: left.join(".git"),
                selected: None,
            };
        }
        for origin in [Origin::Files, Origin::Embedded] {
            for action in [
                A::EditFile(new.clone(), None),
                A::RunExternalEditor(new.clone()),
            ] {
                let _ = a.dispatch_file_action_with(origin, Some(action), busy);
                assert!(!a.file_edit_open() && !new.exists() && a.foreground.is_none());
            }
        }
    }
    Ok(())
}

#[test]
fn source_editor_and_markdown_editor_match_zen_location() -> Result<()> {
    for lang in [UiLang::Ru, UiLang::En] {
        for md in [false, true] {
            let tmp = tempfile::tempdir()?;
            let path = tmp.path().join(if md { "README.md" } else { "route.rs" });
            fs::write(&path, ["text"; 12].join("\n"))?;
            let mut app = WorkspaceApp::new(Screen::Files, None, tmp.path().into(), None, true);
            app.lang = lang;
            let pos = EditorPosition {
                line: 2,
                col: 0,
                scroll_top: 0,
                view_mode: 0,
            };
            assert!(app.install_editor(Origin::Files, path, Some(pos), md, false));
            for zen in [false, true] {
                if zen {
                    app.toggle_editor_zen(std::time::Instant::now());
                }
                let area = Rect::new(0, 0, 64, 24);
                let mut buf = Buffer::empty(area);
                app.draw_edit(area, &mut buf);
                let y = if zen { 23 } else { 22 };
                let row = (0..64).map(|x| buf[(x, y)].symbol()).collect::<String>();
                assert!(
                    row.contains(lang.tr("Line 3, Col 1", "Строка 3, столбец 1"))
                        || (!zen && row.starts_with("3:1 ")),
                    "{row}"
                );
                if !zen {
                    assert_eq!(row.contains(lang.tr("Words: 12", "Слов: 12")), md, "{row}");
                }
            }
        }
    }
    Ok(())
}

#[test]
fn source_editor_and_markdown_editor_share_mc_keys() -> Result<()> {
    use crate::commands::tree::tui::theme::{PaletteName, Tier};
    let tmp = tempfile::tempdir()?;
    for lang in [UiLang::En, UiLang::Ru] {
        for md in [false, true] {
            let path = tmp.path().join(if md { "README.md" } else { "route.rs" });
            fs::write(&path, "text")?;
            let mut app = WorkspaceApp::new(Screen::Files, None, tmp.path().into(), None, true);
            app.lang = lang;
            assert!(app.install_editor(Origin::Files, path, None, md, false));
            for tier in [Tier::T3, Tier::T1, Tier::T0] {
                app.theme = Theme::new(PaletteName::MisanthropicDark, tier);
                for width in [120, 80, 64] {
                    let area = Rect::new(0, 0, width, 24);
                    let mut buf = Buffer::empty(area);
                    app.draw_edit(area, &mut buf);
                    let bar = (0..width)
                        .map(|x| buf[(x, 23)].symbol())
                        .collect::<String>();
                    assert!(!bar.contains("Esc"), "{bar}");
                    for (n, label) in [
                        (9, lang.tr("Ribbon", "Лента")),
                        (10, lang.tr("Close", "Закрыть")),
                    ] {
                        assert!(
                            bar.contains(&format!(
                                "F{n}: {}",
                                crate::commands::tree::tui::ui::system::wrap::display(label, tier)
                            )) || bar.contains(&format!(
                                "{n}{}",
                                crate::commands::tree::tui::ui::system::wrap::display(label, tier)
                            )),
                            "{bar}"
                        );
                    }
                }
            }
            let _ = shell::handle(&Event::Key(KeyEvent::new(K::Esc, M::NONE)), &mut app)?;
            assert!(!app.file_edit_open());
        }
    }
    Ok(())
}

#[test]
fn source_editor_syntax_foregrounds_survive_zen_without_focus_dim() -> Result<()> {
    use crate::commands::tree::tui::theme::{PaletteName, Tier};
    use ratatui_core::style::Color;
    use std::time::{Duration, Instant};
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("route.rs");
    fs::write(
        &path,
        "\n// Atlas\npub fn arrival(time: u32) -> bool {\n    let label = \"route\";\n    time > 0\n}",
    )?;
    let mut app = WorkspaceApp::new(Screen::Files, None, tmp.path().into(), None, true);
    app.theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    app.editor_prefs.zen_focus_dim = false;
    assert!(app.install_editor(Origin::Files, path, None, false, false));
    let deadline = Instant::now() + Duration::from_secs(5);
    while app.has_pending_syntax() {
        assert!(Instant::now() < deadline);
        app.poll_syntax();
        std::thread::sleep(Duration::from_millis(2));
    }
    let colors = |app: &mut WorkspaceApp| {
        let area = Rect::new(0, 0, 120, 36);
        let mut buf = Buffer::empty(area);
        app.draw_edit(area, &mut buf);
        ["Atlas", "fn ", "route\"", "arrival", "u32"].map(|token| {
            (0..area.height)
                .find_map(|y| {
                    let line = (0..area.width)
                        .map(|x| buf[(x, y)].symbol())
                        .collect::<String>();
                    let (prefix, _) = line.split_once(token)?;
                    Some(buf[(prefix.chars().count() as u16, y)].fg)
                })
                .unwrap_or_else(|| panic!("missing {token}"))
        })
    };
    let normal = colors(&mut app);
    assert!(
        normal
            .iter()
            .all(|c| matches!(c, Color::Rgb(..)) && *c != Color::Rgb(250, 249, 245)),
        "{normal:?}"
    );
    assert_eq!(
        std::collections::HashSet::from(normal).len(),
        5,
        "{normal:?}"
    );
    app.toggle_editor_zen(Instant::now());
    assert!(app.editor_zen());
    assert_eq!(colors(&mut app), normal);
    Ok(())
}

#[test]
fn external_sha_and_l2_reload() -> Result<()> {
    for md in [true, false] {
        let d = tempfile::tempdir()?;
        let path = d.path().join(if md { "doc.md" } else { "doc.rs" });
        let mut a = WorkspaceApp::new(Screen::Files, None, d.path().into(), None, true);
        fs::write(&path, "one\ntarget\n")?;
        assert!(a.install_editor(Origin::Files, path.clone(), None, md, false));
        let s = a.file_edit.as_mut().unwrap();
        let mut pos = s.location().position;
        pos.line = 1;
        s.editor.restore_position(pos);
        let replace = |text: &str, stamp: SystemTime| -> Result<()> {
            fs::write(&path, text)?;
            fs::File::options()
                .write(true)
                .open(&path)?
                .set_modified(stamp)?;
            Ok(())
        };
        replace("two\ntarget\n", s.snapshot.unwrap().1)?;
        a.poll_external_editor();
        assert_eq!(
            a.file_edit.as_ref().unwrap().saved_raw.as_deref(),
            Some(b"one\ntarget\n".as_slice())
        );
        let _ = shell::handle(&Event::FocusGained, &mut a)?;
        let s = a.file_edit.as_mut().unwrap();
        assert_eq!(
            s.before_external_raw.as_deref(),
            Some(b"one\ntarget\n".as_slice())
        );
        replace("six\ntarget\n", s.snapshot.unwrap().1)?;
        assert!(s.save(false, a.history_sink.as_ref(), a.lang).is_err());
        assert_eq!(fs::read_to_string(&path)?, "six\ntarget\n");
        fs::write(&path, "new\nsix\ntarget\n")?;
        a.notify_editor_changed();
        let s = a.file_edit.as_ref().unwrap();
        assert!(!s.editor.is_dirty());
        assert_eq!(s.location().position.line, 2);
    }
    Ok(())
}
#[test]
fn dirty_conflict_keep_compare_and_reload() -> Result<()> {
    let d = tempfile::tempdir()?;
    let path = d.path().join("doc.md");
    let mut a = WorkspaceApp::new(Screen::Files, None, d.path().into(), None, true);
    fs::write(&path, "old")?;
    assert!(a.install_editor(Origin::Files, path.clone(), None, true, false));
    let key = |a: &mut WorkspaceApp, k| a.edit_event(&Event::Key(KeyEvent::new(k, M::NONE)), false);
    key(&mut a, K::End);
    key(&mut a, K::Char(char::from(33)));
    fs::write(&path, "new")?;
    let _ = shell::handle(&Event::FocusGained, &mut a)?;
    assert!(a.file_edit.as_ref().unwrap().external_pending());
    key(&mut a, K::Enter);
    let _ = shell::handle(&Event::FocusGained, &mut a)?;
    assert!(!a.file_edit.as_ref().unwrap().external_pending());
    fs::write(&path, "two")?;
    a.notify_editor_changed();
    assert!(a.file_edit.as_ref().unwrap().external_pending());
    key(&mut a, K::Right);
    key(&mut a, K::Enter);
    let view = a.file_edit.as_mut().unwrap().compare.as_mut().unwrap();
    view.wait_ready();
    let [disk, buffer] = view.external_spec().unwrap();
    assert_eq!(disk.read(100).unwrap().bytes, b"two");
    assert_eq!(buffer.read(100).unwrap().bytes, b"old!");
    key(&mut a, K::F(8));
    key(&mut a, K::Esc);
    assert_eq!(fs::read(&path)?, b"two");
    assert!(a.file_edit_is_dirty());
    key(&mut a, K::Right);
    key(&mut a, K::Enter);
    assert!(!a.file_edit_is_dirty());
    assert_eq!(
        a.file_edit.as_ref().unwrap().saved_raw.as_deref(),
        Some(b"two".as_slice())
    );
    Ok(())
}

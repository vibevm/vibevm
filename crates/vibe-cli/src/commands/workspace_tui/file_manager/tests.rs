#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::*;
use anyhow::Result;
use ratatui_crossterm::crossterm::event::{Event, KeyCode as K, KeyEvent, KeyModifiers as M};
use std::{fs, process::Command};
#[test]
fn mc_wire_a_viewer_keybar_wheel_compare_diff_and_dirsize() -> Result<()> {
    use crate::commands::{
        tg_i18n::UiLang,
        tree::tui::settings::{TreeSettings, ui_prefs::read_ui_prefs},
    };
    use ratatui_core::{buffer::Buffer, layout::Rect};
    use ratatui_crossterm::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let (left, right) = (tempfile::tempdir()?, tempfile::tempdir()?);
    let (a, b, sub) = (
        left.path().join("a"),
        right.path().join("a"),
        left.path().join("sub"),
    );
    fs::write(&a, "left\n")?;
    fs::write(&b, "right\n")?;
    fs::create_dir(&sub)?;
    fs::write(sub.join("data"), [0; 42])?;
    let mut w = FileManagerWidget::new(
        FileManagerMode::DualPane,
        left.path().into(),
        Some(right.path().into()),
    );
    w.panes[0].update(vec![(a.clone(), false), (sub, true)], false);
    w.panes[1].update(vec![(b.clone(), false)], false);
    let settings = TreeSettings::new();
    let prefs = settings.load();
    let theme = settings.theme(&prefs);
    let policy = read_ui_prefs(&prefs).1.into();
    let draw = |w: &mut FileManagerWidget| {
        let area = Rect::new(0, 0, 80, 10);
        let mut buf = Buffer::empty(area);
        w.draw(
            area,
            &mut buf,
            &theme,
            &policy,
            &DirMetaCache::default(),
            UiLang::En,
        );
        (0..10)
            .map(|y| (0..80).map(|x| buf[(x, y)].symbol()).collect::<String>())
            .collect::<Vec<_>>()
    };
    let mouse = |kind, column, row| {
        Event::Mouse(MouseEvent {
            kind,
            column,
            row,
            modifiers: M::NONE,
        })
    };
    w.modal = Modal::Viewer(viewer::Viewer::from_bytes(
        "a".into(),
        b"hello\n".repeat(32),
    ));
    let rows = draw(&mut w);
    assert!(rows[0].contains("[TEXT]"));
    let x = rows[9].chars().position(|c| c == '4').unwrap() as u16;
    w.handle(
        &mouse(MouseEventKind::Down(MouseButton::Left), x, 9),
        &mut DirMetaCache::default(),
    );
    assert!(draw(&mut w)[0].contains("[HEX]"));
    w.handle(
        &mouse(MouseEventKind::ScrollDown, 4, 4),
        &mut DirMetaCache::default(),
    );
    assert!(matches!(&w.modal,Modal::Viewer(v) if v.scroll>0));
    press(&mut w, K::Esc, M::NONE);
    assert!(!w.captures());
    for key in ['z', 'd'] {
        press(&mut w, K::Char('x'), M::CONTROL);
        press(&mut w, K::Char(key), M::NONE);
        assert!(w.panes[0].marks.contains(&a) && w.panes[1].marks.contains(&b));
        for p in &mut w.panes {
            p.marks.clear();
        }
    }
    press(&mut w, K::End, M::NONE);
    press(&mut w, K::Char('d'), M::NONE);
    assert!(matches!(w.modal, Modal::Diff(_)));
    w.wait_diff();
    let rows = draw(&mut w);
    assert!(
        rows.iter().skip(2).any(|s| s.contains("left"))
            && rows.iter().skip(2).any(|s| s.contains("right")),
        "{rows:?}"
    );
    press(&mut w, K::Esc, M::NONE);
    assert!(!w.captures());
    press(&mut w, K::Up, M::NONE);
    press(&mut w, K::Char(' '), M::CONTROL);
    let end = Instant::now() + std::time::Duration::from_secs(3);
    while !w.tick() && Instant::now() < end {
        std::thread::yield_now();
    }
    let rows = draw(&mut w);
    let row = rows.iter().find(|r| r.contains("sub/")).unwrap();
    assert!(row.contains("42") && !row.contains("<DIR>"), "{row}");
    press(&mut w, K::Tab, M::NONE);
    assert_eq!(w.active_root(), w.root(1));
    Ok(())
}
fn git(root: &Path, args: &[&str]) -> Result<()> {
    let o = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()?;
    anyhow::ensure!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    Ok(())
}
fn press(w: &mut FileManagerWidget, k: K, m: M) -> Option<FileManagerAction> {
    w.handle(
        &Event::Key(KeyEvent::new(k, m)),
        &mut DirMetaCache::default(),
    )
}
#[test]
fn vfs4_f8_refuses_registered_primary_linked_unmanaged_ancestor_nested_and_git_dir_even_empty_cache()
-> Result<()> {
    let t = tempfile::tempdir()?;
    let primary = t.path().join("repo");
    fs::create_dir(&primary)?;
    git(&primary, &["init", "-q"])?;
    git(
        &primary,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "--allow-empty",
            "-qm",
            "base",
        ],
    )?;
    git(&primary, &["worktree", "add", "--detach", "../linked"])?;
    let linked = t.path().join("linked");
    assert_eq!(
        super::input::compare_target(&linked)?,
        primary.canonicalize()?
    );
    git(&primary, &["worktree", "lock", "../linked"])?;
    let nested = t.path().join("folder/repo");
    fs::create_dir_all(&nested)?;
    git(&nested, &["init", "-q"])?;
    for p in [
        &primary,
        &linked,
        &primary.join(".git"),
        t.path(),
        &t.path().join("folder"),
    ] {
        assert!(
            FsOp::Delete(vec![p.into()])
                .run(std::slice::from_ref(&primary))
                .unwrap_err()
                .to_string()
                .contains("vwt remove")
        );
        assert!(p.exists());
    }
    git(&primary, &["worktree", "unlock", "../linked"])?;
    fs::remove_dir_all(&linked)?;
    fs::create_dir(&linked)?;
    assert!(FsOp::Delete(vec![linked.clone()]).run(&[primary]).is_err());
    assert!(linked.exists());
    Ok(())
}
#[test]
fn vfs4_f8_unlinks_symlink_without_deleting_target_and_defaults_deny_on_esc() -> Result<()> {
    let t = tempfile::tempdir()?;
    let p = t.path().join("file");
    fs::write(&p, b"keep")?;
    let mut w = FileManagerWidget::new(FileManagerMode::SinglePane, t.path().into(), None);
    w.panes[0].update(vec![(p.clone(), false)], false);
    for cancel in [K::Enter, K::Esc] {
        press(&mut w, K::F(8), M::NONE);
        assert!(w.captures());
        assert!(press(&mut w, cancel, M::NONE).is_none());
        assert!(!w.captures());
    }
    #[cfg(unix)]
    {
        let link = t.path().join("alias");
        std::os::unix::fs::symlink(&p, &link)?;
        FsOp::Delete(vec![link.clone()]).run(&[])?;
        assert!(!link.exists());
    }
    assert_eq!(fs::read(p)?, b"keep");
    Ok(())
}
#[test]
fn vfs4_f5_stages_no_clobber_refuses_self_overlap_existing_dir_and_reports_truthful_cow()
-> Result<()> {
    let t = tempfile::tempdir()?;
    let dest = t.path().join("dest");
    fs::create_dir(&dest)?;
    let dir = t.path().join("src");
    fs::create_dir(&dir)?;
    let p = dir.join("file");
    fs::write(&p, b"payload")?;
    #[cfg(unix)]
    std::os::unix::fs::symlink("file", dir.join("alias"))?;
    for (sources, to) in [
        (vec![dir.clone()], dir.clone()),
        (vec![dir.clone(), p.clone()], dest.clone()),
        (vec![p.clone()], dir.clone()),
    ] {
        assert!(FsOp::Copy(sources, to).run(&[]).is_err());
    }
    let status = FsOp::Copy(vec![dir.clone()], dest.clone()).run(&[])?;
    assert!(status == "Copied" || status == "Copied · CoW ✓ (1 cloned)");
    assert_eq!(fs::read(dest.join("src/file"))?, b"payload");
    #[cfg(unix)]
    assert_eq!(fs::read_link(dest.join("src/alias"))?, Path::new("file"));
    assert!(FsOp::Copy(vec![dir], dest.clone()).run(&[]).is_err());
    assert_eq!(fs::read_dir(dest)?.count(), 1);
    Ok(())
}
#[test]
fn vfs4_f6_exdev_move_refuses_occupied_and_worktree_rename_and_f7_rejects_traversal() -> Result<()>
{
    let t = tempfile::tempdir()?;
    let root = t.path();
    for n in ["..", "a/b", "/absolute", "C:foo", "."] {
        assert!(FsOp::Mkdir(root.into(), n.into()).run(&[]).is_err())
    }
    FsOp::Mkdir(root.into(), "sub".into()).run(&[])?;
    assert!(FsOp::Mkdir(root.into(), "sub".into()).run(&[]).is_err());
    let p = root.join("a");
    fs::write(&p, b"keep")?;
    assert!(FsOp::Rename(p.clone(), "sub".into()).run(&[]).is_err());
    assert_eq!(fs::read(&p)?, b"keep");
    FsOp::Rename(p, "b".into()).run(&[])?;
    let b = root.join("b");
    let occupied_dir = root.join("sub");
    fs::write(occupied_dir.join("b"), b"occupied")?;
    assert!(
        FsOp::Move(vec![b.clone()], occupied_dir.clone())
            .run(&[])
            .is_err()
    );
    assert_eq!(fs::read(&b)?, b"keep");
    assert_eq!(fs::read(occupied_dir.join("b"))?, b"occupied");
    #[cfg(target_os = "linux")]
    if let Ok(other) = tempfile::tempdir_in("/dev/shm") {
        use std::os::unix::fs::MetadataExt;
        if fs::metadata(root)?.dev() != fs::metadata(other.path())?.dev() {
            FsOp::Move(vec![b.clone()], other.path().into()).run(&[])?;
            assert!(!b.exists());
            assert_eq!(fs::read(other.path().join("b"))?, b"keep");
        }
    }
    git(&root.join("sub"), &["init", "-q"])?;
    assert!(
        FsOp::Rename(root.join("sub"), "other".into())
            .run(&[])
            .is_err()
    );
    Ok(())
}
#[test]
fn vfs4_f3_viewer_bounds_binary_strips_ansi_scrolls_and_returns_to_exact_row() -> Result<()> {
    let t = tempfile::tempdir()?;
    let p = t.path().join("b");
    fs::write(&p, b"\x1b[31mred\nline2\x1b[0m")?;
    let mut w = FileManagerWidget::new(FileManagerMode::DualPane, t.path().into(), None);
    w.panes[0].update(vec![(p.clone(), false), (t.path().join("a"), false)], false);
    press(&mut w, K::Down, M::NONE);
    press(&mut w, K::F(3), M::NONE);
    let end = Instant::now() + std::time::Duration::from_secs(3);
    while !w.tick() && Instant::now() < end {
        std::thread::yield_now()
    }
    press(&mut w, K::Down, M::NONE);
    assert!(matches!(&w.modal,Modal::Viewer(v) if v.text=="red\nline2" && v.scroll==1));
    press(&mut w, K::Esc, M::NONE);
    assert_eq!(w.panes[0].selected().unwrap().0, p);
    Ok(())
}
#[test]
fn vfs4_headless_single_and_dual_pane_marks_filter_swap_sync_parent_compare_mouse_and_f4_precedence()
 {
    let mut w = FileManagerWidget::new(
        FileManagerMode::DualPane,
        "/left".into(),
        Some("/right".into()),
    );
    w.panes[0].update(
        vec![("/left/alpha".into(), false), ("/left/beta".into(), false)],
        false,
    );
    press(&mut w, K::Insert, M::NONE);
    assert_eq!(w.panes[0].marks.len(), 1);
    press(&mut w, K::Char('/'), M::NONE);
    press(&mut w, K::Char('b'), M::NONE);
    press(&mut w, K::Enter, M::NONE);
    assert!(
        matches!(press(&mut w,K::F(4),M::NONE),Some(FileManagerAction::RunExternalEditor(p)) if p==Path::new("/left/beta"))
    );
    press(&mut w, K::Char('u'), M::CONTROL);
    assert_eq!(w.root(1), Path::new("/left"));
    press(&mut w, K::Char('i'), M::ALT);
    assert_eq!(w.root(0), Path::new("/left"));
}

#[test]
fn vfs4_single_pane_mouse_targets_and_literal_filter() {
    use crate::commands::{
        tg_i18n::UiLang,
        tree::tui::{settings::TreeSettings, theme::worktree_color::WorktreeColorPolicy},
    };
    use ratatui_core::{buffer::Buffer, layout::Rect};
    use ratatui_crossterm::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let mut w = FileManagerWidget::new(FileManagerMode::SinglePane, "/root".into(), None);
    w.panes[0].update(
        vec![("/root/a".into(), false), ("/root/dir".into(), true)],
        false,
    );
    let area = Rect::new(0, 0, 60, 8);
    let mut buf = Buffer::empty(area);
    let settings = TreeSettings::new();
    let prefs = settings.load();
    let theme = settings.theme(&prefs);
    let policy: WorktreeColorPolicy =
        crate::commands::tree::tui::settings::ui_prefs::read_ui_prefs(&prefs)
            .1
            .into();
    let mut cache = DirMetaCache::default();
    w.draw(area, &mut buf, &theme, &policy, &mut cache, UiLang::En);
    assert_eq!(w.panes[0].cursor, 1);
    let rule = if theme.tier().uses_ascii_frames() {
        "|"
    } else {
        "│"
    };
    for columns in [
        ["Name", "Size", "MTime"],
        ["Name", "Name", "Name"],
        ["Name", "Perms", "MTime"],
    ] {
        let header: String = (2..58).map(|x| buf[(x, 1)].symbol()).collect();
        for name in columns {
            assert!(header.contains(name), "{header}");
        }
        for y in 1..6 {
            assert!((1..59).all(|x| buf[(x, y)].symbol() != rule));
        }
        press(&mut w, K::Char('t'), M::ALT);
        buf.reset();
        w.draw(area, &mut buf, &theme, &policy, &cache, UiLang::En);
    }
    let click = |row| {
        Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 4,
            row,
            modifiers: M::NONE,
        })
    };
    assert!(matches!(
        w.handle(&click(7), &mut cache),
        Some(FileManagerAction::OpenSearchEverywhere)
    ));
    w.handle(&click(3), &mut cache);
    w.handle(&click(3), &mut cache);
    assert_eq!(w.root(0), Path::new("/root/dir"));
    press(&mut w, K::Tab, M::NONE);
    assert_eq!(w.focus, 0);
    press(&mut w, K::Char('/'), M::NONE);
    press(&mut w, K::Char('ф'), M::NONE);
    assert_eq!(w.panes[0].filter, "ф");
}

#[test]
fn mc_parent_ascent_remembers_child_cursor_and_preserves_hidden_toggle() {
    let child = Path::new("/repo/crates/vibe-cli");
    let mut w = FileManagerWidget::new(FileManagerMode::SinglePane, child.into(), None);
    press(&mut w, K::Char('.'), M::NONE);
    press(&mut w, K::Backspace, M::NONE);
    let p = &mut w.panes[0];
    assert_eq!(p.root, child.parent().unwrap());
    let rows = ["vibe-actions", "vibe-cli", "vibe-wt"].map(|n| (p.root.join(n), true));
    p.update(rows.into(), false);
    assert!(p.hidden);
    assert_eq!(p.selected().unwrap().0, child);
}

#[test]
fn mc_masks_search_and_parent_guard() {
    let mut w = FileManagerWidget::new(FileManagerMode::DualPane, "/a".into(), None);
    w.panes[0].update(
        ["z.a", "a.z"]
            .map(|n| (Path::new("/a").join(n), false))
            .into(),
        false,
    );
    for (keys, count) in [("+*.z", 1), ("-?.z", 0), ("*", 2)] {
        for c in keys.chars() {
            press(&mut w, K::Char(c), M::NONE);
        }
        if keys != "*" {
            press(&mut w, K::Enter, M::NONE);
        }
        assert_eq!(w.panes[0].marks.len(), count);
    }
    press(&mut w, K::Char('s'), M::ALT);
    press(&mut w, K::Char('z'), M::NONE);
    assert_eq!(w.panes[0].cursor, 2);
    press(&mut w, K::Esc, M::NONE);
    press(&mut w, K::F(9), M::NONE);
    assert!(w.captures());
    press(&mut w, K::F(10), M::NONE);
    assert!(!w.captures());
    for c in ['q', 'i'] {
        press(&mut w, K::Char('x'), M::CONTROL);
        press(&mut w, K::Char(c), M::NONE);
        assert_eq!(w.preview, Some(c));
    }
    let p = &mut w.panes[0];
    p.sort = pane::SortKey::Ext;
    p.sort_rows();
    assert_eq!(p.cursor, 1);
    assert_eq!(p.selected().unwrap().0, Path::new("/a/z.a"));
    p.marks.clear();
    p.cursor = 0;
    assert!(p.sources().is_empty());
    press(&mut w, K::Insert, M::NONE);
    assert!(w.panes[0].marks.is_empty());
}

#[test]
fn mc_b1_archive_guarded_extract_find_panelize_options_md_and_mc_frame() -> Result<()> {
    use super::super::dir_prober::FileEntryMeta;
    use crate::commands::{
        tg_i18n::UiLang,
        tree::tui::settings::{TreeSettings, ui_prefs::read_ui_prefs},
    };
    use ratatui_core::{buffer::Buffer, layout::Rect};
    use std::io::Write;
    let (left, right) = (tempfile::tempdir()?, tempfile::tempdir()?);
    let archive = left.path().join("a.zip");
    let only_match = left.path().join("only_match.txt");
    let mut zip = zip::ZipWriter::new(fs::File::create(&archive)?);
    zip.start_file("hello.txt", zip::write::SimpleFileOptions::default())?;
    zip.write_all(b"hi")?;
    zip.finish()?;
    fs::write(&only_match, "needle")?;
    let mut w = FileManagerWidget::new(
        FileManagerMode::DualPane,
        left.path().into(),
        Some(right.path().into()),
    );
    w.panes[0].update(
        vec![(archive.clone(), false), (only_match.clone(), false)],
        false,
    );
    let key = |w: &mut FileManagerWidget, k| press(w, k, M::NONE);
    key(&mut w, K::Enter);
    assert!(matches!(w.modal, Modal::Archive(_)));
    key(&mut w, K::Down);
    let Some(FileManagerAction::RequestFsOp(op @ FsOp::ExtractArchive(..))) = key(&mut w, K::F(5))
    else {
        panic!("expected guarded extraction")
    };
    let output = right.path().join("hello.txt");
    assert!(!output.exists());
    op.run(&[])?;
    assert_eq!(fs::read(output)?, b"hi");
    key(&mut w, K::F(10));
    assert!(!w.captures());
    key(&mut w, K::Insert);
    assert!(w.panes[0].marks.contains(&archive));
    press(&mut w, K::Char('?'), M::ALT);
    assert!(matches!(w.modal, Modal::Find(_)));
    key(&mut w, K::Tab);
    for c in "needle".chars() {
        key(&mut w, K::Char(c));
    }
    key(&mut w, K::Enter);
    let deadline = Instant::now() + std::time::Duration::from_secs(3);
    while matches!(&w.modal, Modal::Find(f) if f.running()) {
        assert!(Instant::now() < deadline);
        w.tick();
        std::thread::yield_now();
    }
    key(&mut w, K::F(5));
    assert_eq!(w.panes[0].sources(), [only_match.clone()]);
    let option = |w: &mut FileManagerWidget, row| {
        for k in [K::F(9), K::Left, K::Left] {
            key(w, k);
        }
        for _ in 0..row {
            key(w, K::Down);
        }
        key(w, K::Enter);
    };
    option(&mut w, 1);
    assert!(w.panes[0].sort_rev);
    w.apply_probe_updates(
        ProbeOwner::FilesLeft,
        Update::Files(vec![(archive, false)], false),
    );
    assert_eq!(w.panes[0].sources(), [only_match.clone()]);
    let settings = TreeSettings::new();
    let prefs = settings.load();
    let theme = settings.theme(&prefs);
    let draw = |w: &mut FileManagerWidget| {
        let area = Rect::new(0, 0, 120, 14);
        let mut buf = Buffer::empty(area);
        w.draw(
            area,
            &mut buf,
            &theme,
            &read_ui_prefs(&prefs).1.into(),
            &DirMetaCache::default(),
            UiLang::En,
        );
        (0..14)
            .map(|y| (0..60).map(|x| buf[(x, y)].symbol()).collect::<String>())
            .collect::<Vec<_>>()
    };
    w.status.clear();
    let rows = draw(&mut w);
    assert!(rows[0].contains("[Panelized: 1]"));
    assert!(rows[2].contains("/.."));
    let side = if theme.tier().uses_ascii_frames() {
        '|'
    } else {
        '│'
    };
    for row in &rows[1..12] {
        assert_eq!(row.matches(side).count(), 2, "{row}");
    }
    key(&mut w, K::Backspace);
    assert!(!w.panes[0].panelized);
    assert_eq!(w.active_root(), left.path());
    w.panes[0].update(vec![(only_match.clone(), false)], false);
    w.panes[0].meta.insert(
        only_match,
        FileEntryMeta {
            mtime_secs: 1_765_500_000,
            unix_mode: 0o100755,
            size: 42,
            ..Default::default()
        },
    );
    for _ in 0..2 {
        press(&mut w, K::Char('t'), M::ALT);
    }
    let rows = draw(&mut w);
    assert!(rows[3].contains("2025-12-12 00:40") && rows[3].contains("-rwxr-xr-x"));
    assert!(!w.prefer_external_md());
    option(&mut w, 2);
    assert!(w.prefer_external_md());
    w.set_prefer_external_md(false);
    assert!(!w.prefer_external_md());
    Ok(())
}

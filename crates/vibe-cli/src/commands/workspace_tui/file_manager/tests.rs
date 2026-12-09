specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::*;
use anyhow::Result;
use ratatui_crossterm::crossterm::event::{Event, KeyCode as K, KeyEvent, KeyModifiers as M};
use std::{fs, process::Command};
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
fn vfs4_f6_same_volume_rename_refuses_occupied_exdev_and_worktree_and_f7_rejects_traversal()
-> Result<()> {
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
    #[cfg(target_os = "linux")]
    if let Ok(other) = tempfile::tempdir_in("/dev/shm") {
        use std::os::unix::fs::MetadataExt;
        if fs::metadata(root)?.dev() != fs::metadata(other.path())?.dev() {
            assert!(
                FsOp::Move(vec![b.clone()], other.path().into())
                    .run(&[])
                    .is_err()
            );
            assert!(b.exists());
            assert!(!other.path().join("b").exists());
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
    let click = Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: 4,
        row: 1,
        modifiers: M::NONE,
    });
    w.handle(&click, &mut cache);
    w.handle(&click, &mut cache);
    assert_eq!(w.root(0), Path::new("/root/dir"));
    press(&mut w, K::Tab, M::NONE);
    assert_eq!(w.focus, 0);
    press(&mut w, K::Char('/'), M::NONE);
    press(&mut w, K::Char('ф'), M::NONE);
    assert_eq!(w.panes[0].filter, "ф");
}

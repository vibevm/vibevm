#![deny(unsafe_code)]
use super::super::{Screen, WorkspaceApp, actions_catalog::WorkspaceActionCtx, shell};
use super::*;
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{Event, KeyCode as K, KeyEvent, KeyModifiers as M};
use std::{fs, time::Instant};
fn key(k: K, m: M) -> Event {
    Event::Key(KeyEvent::new(k, m))
}
fn press(w: &mut FileManagerWidget, k: K, m: M) -> Option<FileManagerAction> {
    w.handle(&key(k, m), &mut DirMetaCache::default())
}
fn wait(w: &mut FileManagerWidget) {
    let start = Instant::now();
    while w.comparison.busy() {
        assert!(start.elapsed().as_secs() < 10);
        w.tick();
        std::thread::yield_now();
    }
}
fn screen(app: &mut WorkspaceApp) -> String {
    let a = Rect::new(0, 0, 120, 36);
    let mut b = Buffer::empty(a);
    shell::draw(a, &mut b, app);
    a.positions().map(|p| b[p].symbol()).collect()
}
fn fixture() -> (tempfile::TempDir, WorkspaceApp) {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    let path = root.join("src/example");
    fs::create_dir(root.join("src")).unwrap();
    fs::write(&path, "old value\n").unwrap();
    for args in [
        &["init", "-qb", "main"][..],
        &["add", "src"],
        &[
            "-c",
            "user.name=Tester",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-qm",
            "base",
        ],
    ] {
        assert!(
            std::process::Command::new("git")
                .current_dir(root)
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }
    fs::write(&path, "new value\n").unwrap();
    let mut app = WorkspaceApp::new(Screen::Projects, None, root.into(), None, true);
    app.active = Screen::Files;
    app.files = FileManagerWidget::new(FileManagerMode::DualPane, root.into(), Some(root.into()));
    (d, app)
}
#[test]
fn picker_to_file_and_directory() {
    let (dir, mut app) = fixture();
    let root = dir.path();
    let path = root.join("src/example");
    for (c, target, folder) in [('b', path.clone(), false), ('r', root.join("src"), true)] {
        let w = &mut app.files;
        w.panes[0].update(vec![(target, folder)], false);
        w.panes[0].cursor = 1;
        press(w, K::Char(c), M::ALT);
        wait(w);
        assert!(w.captures());
        press(w, K::Enter, M::NONE);
        wait(w);
        if folder {
            assert!(w.comparison.listing());
            assert!(screen(&mut app).contains("src/example"));
        } else {
            assert!(w.comparison.diff());
            let text = screen(&mut app);
            assert!(
                text.contains("main:src/example")
                    && text.contains("old value")
                    && text.contains("new value"),
                "{text}"
            );
            assert!(
                matches!(press(&mut app.files,K::Char('e'),M::NONE),Some(FileManagerAction::EditFile(p,Some(1))) if p==path)
            );
        }
        press(&mut app.files, K::Esc, M::NONE);
        assert!(!app.files.captures());
    }
}
#[test]
fn one_sided_pairs_restore_filtered_cursor() {
    let d = tempfile::tempdir().unwrap();
    let left = d.path().join("left");
    let right = d.path().join("right");
    for root in [&left, &right] {
        fs::create_dir(root).unwrap();
        for name in ["a", "b"] {
            fs::write(
                root.join(format!(
                    "{}-{name}",
                    root.file_name().unwrap().to_string_lossy()
                )),
                format!("second {name}\n"),
            )
            .unwrap();
        }
    }
    let mut app = WorkspaceApp::new(Screen::Projects, None, left.clone(), None, true);
    app.active = Screen::Files;
    app.files = FileManagerWidget::new(FileManagerMode::DualPane, left, Some(right));
    press(&mut app.files, K::Char('x'), M::CONTROL);
    press(&mut app.files, K::Char('D'), M::SHIFT);
    wait(&mut app.files);
    for (filter, open) in [('l', K::Enter), ('r', K::F(3))] {
        press(&mut app.files, K::Char(filter), M::NONE);
        press(&mut app.files, K::Down, M::NONE);
        let before = screen(&mut app);
        assert!(WorkspaceActionCtx::capture(&app).compare_active);
        press(&mut app.files, open, M::NONE);
        wait(&mut app.files);
        assert!(WorkspaceActionCtx::capture(&app).diff_active);
        let text = screen(&mut app);
        assert!(
            text.contains("second b") && !text.contains("Missing file"),
            "{text}"
        );
        press(&mut app.files, K::Esc, M::NONE);
        assert_eq!(screen(&mut app), before);
    }
}
#[test]
fn history_screens_compare_and_return() {
    let (d, mut app) = fixture();
    assert!(app.branches.refresh_from_repo(d.path()));
    app.branches.selected_ref = Some("refs/heads/main".into());
    app.log.load_sync_for_test(d.path());
    for active in [Screen::Branches, Screen::Log] {
        app.active = active;
        let send = |app: &mut WorkspaceApp, k| {
            let _ = shell::handle(&key(k, M::NONE), app).unwrap();
            let start = Instant::now();
            while super::super::compare_ui::current(app).unwrap().busy() {
                assert!(start.elapsed().as_secs() < 10);
                app.log.poll();
                app.branches.poll();
                std::thread::yield_now();
            }
        };
        send(&mut app, K::Char('='));
        assert!(WorkspaceActionCtx::capture(&app).compare_active);
        assert!(screen(&mut app).contains("src/example"));
        send(&mut app, K::Char('?'));
        assert!(app.help.open);
        send(&mut app, K::Esc);
        assert!(!app.help.open);
        send(&mut app, K::Enter);
        assert!(WorkspaceActionCtx::capture(&app).diff_active);
        assert!(screen(&mut app).contains("old value"));
        send(&mut app, K::Esc);
        assert!(WorkspaceActionCtx::capture(&app).compare_active);
        send(&mut app, K::Esc);
        assert!(!WorkspaceActionCtx::capture(&app).captures_keys);
        assert_eq!(app.active, active);
    }
}

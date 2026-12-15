specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::super::{ForegroundRequest, Screen, WorkspaceApp, shell, tui_store::TuiStoreLayout};
use super::*;
use ratatui_crossterm::crossterm::event::{Event, KeyCode as K, KeyEvent, KeyModifiers as M};
use std::{fs, process::Command};
fn git(root: &Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}
fn repo() -> tempfile::TempDir {
    let t = tempfile::tempdir().unwrap();
    git(t.path(), &["init", "-qb", "main"]);
    git(t.path(), &["config", "user.name", "Tester"]);
    git(
        t.path(),
        &["config", "user.email", "tester@example.invalid"],
    );
    git(t.path(), &["config", "commit.gpgsign", "false"]);
    git(t.path(), &["commit", "--allow-empty", "-qm", "init"]);
    t
}
fn key(w: &mut FileManagerWidget, code: K, mods: M) {
    w.handle(
        &Event::Key(KeyEvent::new(code, mods)),
        &mut DirMetaCache::default(),
    );
}
fn rows(w: &FileManagerWidget) -> Vec<PathBuf> {
    w.panes[w.focus].rows.iter().map(|r| r.0.clone()).collect()
}
#[test]
fn panelize_presets_actual_rows_and_backspace() {
    let t = repo();
    let root = t.path();
    fs::write(root.join("tracked.rs"), "before").unwrap();
    fs::write(root.join(".gitignore"), "ignored.rs\n").unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "files"]);
    fs::write(root.join("tracked.rs"), "after").unwrap();
    fs::write(root.join("new.rs"), "new").unwrap();
    fs::write(root.join("ignored.rs"), "ignored").unwrap();
    let mut w = FileManagerWidget::new(FileManagerMode::SinglePane, root.into(), None);
    for (preset, names) in [
        (0, vec!["tracked.rs"]),
        (1, vec!["new.rs"]),
        (3, vec!["ignored.rs", "new.rs", "tracked.rs"]),
    ] {
        key(&mut w, K::Char('x'), M::CONTROL);
        key(&mut w, K::Char('!'), M::NONE);
        assert!(matches!(w.modal, Modal::Panelize(_)));
        for _ in 0..preset {
            key(&mut w, K::Down, M::NONE);
        }
        key(&mut w, K::Enter, M::NONE);
        assert!(w.panes[0].panelized, "{}", w.status);
        assert_eq!(
            rows(&w),
            names.iter().map(|n| root.join(n)).collect::<Vec<_>>()
        );
        assert!(
            w.status
                .starts_with(&format!("Panelized {} file(s):", names.len()))
        );
        key(&mut w, K::Backspace, M::NONE);
        assert!(!w.panes[0].panelized);
        assert_eq!(w.root(0), root);
    }
    let large = root.join("large");
    fs::File::create(&large)
        .unwrap()
        .set_len(1_048_577)
        .unwrap();
    assert_eq!(panelize::preset_paths(root, 2).unwrap(), [large]);
    w.menu(2);
    let names = menu::labels(2, &[]);
    let index = names.iter().position(|s| s == "Panelize").unwrap();
    for _ in 0..index {
        key(&mut w, K::Down, M::NONE);
    }
    key(&mut w, K::Enter, M::NONE);
    assert!(matches!(w.modal, Modal::Panelize(_)));
    key(&mut w, K::Esc, M::NONE);
    assert!(!w.captures());
}
#[test]
fn saved_filter_roundtrip_apply_delete() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().join("files");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("yes.rs"), "12345").unwrap();
    fs::write(root.join("small.rs"), "x").unwrap();
    fs::write(root.join("no.txt"), "12345").unwrap();
    let store = TuiStoreLayout::from_settings_dir(t.path().join("settings"));
    let f = panelize::SavedPanelizeFilter {
        name: "Rust >=5".into(),
        glob_pattern: "*.rs".into(),
        min_bytes: Some(5),
    };
    panelize::save(&store, std::slice::from_ref(&f)).unwrap();
    assert_eq!(panelize::load(&store).unwrap(), [f]);
    let mut w = FileManagerWidget::new(FileManagerMode::SinglePane, root.clone(), None);
    w.modal = Modal::Panelize(panelize::PanelizeModal::new(
        root.clone(),
        Some(store.clone()),
    ));
    for _ in 0..4 {
        key(&mut w, K::Down, M::NONE);
    }
    key(&mut w, K::Enter, M::NONE);
    assert!(w.panes[0].panelized);
    assert_eq!(rows(&w), [root.join("yes.rs")]);
    w.modal = Modal::Panelize(panelize::PanelizeModal::new(
        root.clone(),
        Some(store.clone()),
    ));
    for _ in 0..4 {
        key(&mut w, K::Down, M::NONE);
    }
    key(&mut w, K::Delete, M::NONE);
    assert!(panelize::load(&store).unwrap().is_empty());
    key(&mut w, K::Char('s'), M::NONE);
    for c in "Saved".chars() {
        key(&mut w, K::Char(c), M::NONE);
    }
    key(&mut w, K::Tab, M::NONE);
    for c in ".rs".chars() {
        key(&mut w, K::Char(c), M::NONE);
    }
    key(&mut w, K::Enter, M::NONE);
    assert_eq!(panelize::load(&store).unwrap()[0].glob_pattern, "*.rs");
    key(&mut w, K::Enter, M::NONE);
    assert_eq!(rows(&w), [root.join("small.rs"), root.join("yes.rs")]);
}
#[test]
fn compare_nodes_modes_and_same_name_diff_pair() {
    use viewer::viewer_diff::CompareMode::*;
    let l = tempfile::tempdir().unwrap();
    let r = tempfile::tempdir().unwrap();
    fs::write(l.path().join("same"), "left").unwrap();
    fs::write(r.path().join("same"), "right!").unwrap();
    fs::write(l.path().join("left-only"), "x").unwrap();
    fs::write(r.path().join("right-only"), "y").unwrap();
    let mut w = FileManagerWidget::new(FileManagerMode::SinglePane, l.path().into(), None);
    for (mode, label) in [
        (Quick, "Quick"),
        (SizeOnly, "SizeOnly"),
        (ThoroughSha256, "ThoroughSha256"),
    ] {
        w.open_compare_pair(l.path().into(), r.path().into(), mode);
        assert!(w.mode == FileManagerMode::DualPane);
        assert_eq!(
            w.status,
            format!("Compare ({label}): 2 left, 2 right differ")
        );
        assert_eq!(
            w.panes[0].marks,
            [l.path().join("same"), l.path().join("left-only")].into()
        );
        assert_eq!(
            w.panes[1].marks,
            [r.path().join("same"), r.path().join("right-only")].into()
        );
    }
    for (i, root) in [l.path(), r.path()].into_iter().enumerate() {
        w.panes[i].update(vec![(root.join("same"), false)], false);
    }
    // The counterpart is selected by filename, independent of the opposite cursor.
    w.panes[1].cursor = 0;
    w.open_diff_for_selected_pair();
    assert!(matches!(w.modal, Modal::Diff(_)));
    key(&mut w, K::Esc, M::NONE);
    w.focus = 1;
    w.panes[1].cursor = 1;
    w.panes[0].cursor = 0;
    w.open_diff_for_selected_pair();
    assert!(matches!(w.modal, Modal::Diff(_)));
}
fn ctrl_o(app: &mut WorkspaceApp) {
    let _ = shell::handle_with_hint(
        &Event::Key(KeyEvent::new(K::Char('o'), M::CONTROL)),
        None,
        app,
    )
    .unwrap();
}
fn take_dir(app: &mut WorkspaceApp) -> PathBuf {
    match app.foreground.take() {
        Some(ForegroundRequest::Subshell(path)) => path,
        _ => panic!("missing subshell"),
    }
}
#[test]
fn subshell_cross_tab_selected_checkout_and_overlay_guards() {
    let t = repo();
    let root = t.path();
    let child = root.join("child");
    git(
        root,
        &["worktree", "add", "-b", "child", child.to_str().unwrap()],
    );
    git(root, &["branch", "deferred"]);
    let mut app = WorkspaceApp::new(Screen::Files, None, root.into(), None, true);
    app.files.retarget_left(child.clone());
    ctrl_o(&mut app);
    assert_eq!(take_dir(&mut app), child);
    app.active = Screen::Worktrees;
    app.worktrees.seed_test_checkout(child.clone());
    assert_eq!(app.worktrees.selected_worktree_path(), Some(child.clone()));
    ctrl_o(&mut app);
    assert_eq!(take_dir(&mut app), child);
    app.active = Screen::Branches;
    assert!(app.branches.refresh_from_repo(root));
    app.branches.selected_ref = Some("refs/heads/child".into());
    ctrl_o(&mut app);
    assert_eq!(take_dir(&mut app), child);
    app.branches.selected_ref = Some("refs/heads/deferred".into());
    ctrl_o(&mut app);
    assert_eq!(take_dir(&mut app), root);
    app.help.open = true;
    ctrl_o(&mut app);
    assert!(app.foreground.is_none());
    app.help.open = false;
    app.worktrees.selector_prompt = Some(("Name".into(), None));
    ctrl_o(&mut app);
    assert!(app.foreground.is_none());
    app.worktrees.selector_prompt = None;
    app.active = Screen::Files;
    app.files.modal = Modal::Filter;
    ctrl_o(&mut app);
    assert!(app.foreground.is_none());
    app.files.modal = Modal::None;
    app.project_picker = Some(Default::default());
    ctrl_o(&mut app);
    assert!(app.foreground.is_none());
}

#[test]
fn subshell_refuses_running_worktree_job() {
    let t = repo();
    let root = t.path();
    let mut app = WorkspaceApp::new(Screen::Worktrees, None, root.into(), None, true);
    assert!(app.refresh_worktrees(Some((root.join(".git"), root.into()))));
    let deadline = Instant::now() + std::time::Duration::from_secs(8);
    while app.worktrees.pending_focus().is_some() {
        app.probe_tick();
        assert!(Instant::now() < deadline);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    // The empty create name fails before mutation; completion remains pending until polled.
    let job = app.parity_invalid_create_request().unwrap();
    let _ = app.submit(super::super::PendingAction::Worktree(Box::new(job)));
    assert!(app.worktree_job_running());
    ctrl_o(&mut app);
    assert!(app.foreground.is_none());
    let area = ratatui_core::layout::Rect::new(0, 0, 120, 1);
    let mut buffer = ratatui_core::buffer::Buffer::empty(area);
    app.flash
        .as_ref()
        .unwrap()
        .render(area, &mut buffer, &app.theme);
    let text: String = buffer.content.iter().map(|cell| cell.symbol()).collect();
    assert!(
        text.contains("Worktree operation in progress; subshell refused"),
        "{text}"
    );
    let end = Instant::now() + std::time::Duration::from_secs(8);
    while app.worktree_job_running() {
        app.poll_jobs();
        assert!(Instant::now() < end);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

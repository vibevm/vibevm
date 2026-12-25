#![deny(unsafe_code)]

use super::{
    measuring_backend::{CountingWriter, MeasuringBackend, measure_event_and_frame, measure_frame},
    surface::{ALL_SURFACES, LatencySurface, OverlaySurface, surface_spec},
};
use crate::commands::{
    tree::tui::ui::PreviewMode,
    workspace_tui::{
        Screen, WorkspaceApp,
        dir_prober::{ProbeOwner, Update},
        files_bridge,
    },
};
use ratatui_core::{
    layout::Rect,
    terminal::{Terminal, TerminalOptions, Viewport},
};
use ratatui_crossterm::crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseEvent, MouseEventKind,
};

fn new_measured_terminal(cols: u16, rows: u16) -> Terminal<MeasuringBackend<CountingWriter>> {
    let backend = MeasuringBackend::new(CountingWriter::default());
    Terminal::with_options(
        backend,
        TerminalOptions {
            viewport: Viewport::Fixed(Rect::new(0, 0, cols, rows)),
        },
    )
    .unwrap()
}

#[test]
fn file_editor_zen_frame_budgets() {
    for md in [false, true] {
        for zen in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let path = root.path().join(if md { "notes.md" } else { "notes.txt" });
            std::fs::write(&path, "hello\n\nworld").unwrap();
            let mut app = WorkspaceApp::new(Screen::Files, None, root.path().into(), None, true);
            assert!(app.install_editor(files_bridge::Origin::Files, path, None, md, false));
            if zen {
                app.toggle_editor_zen(std::time::Instant::now());
            }
            let mut terminal = new_measured_terminal(120, 36);
            measure_frame(&mut terminal, &mut app);
            for (kind, keys) in [
                ("typing", [KeyCode::Char('x'), KeyCode::Backspace]),
                ("cursor", [KeyCode::Right, KeyCode::Left]),
            ] {
                let mut times = Vec::new();
                let mut bytes = Vec::new();
                for key in keys.into_iter().cycle().take(40) {
                    let event = Event::Key(KeyEvent::new(key, KeyModifiers::NONE));
                    let frame = measure_event_and_frame(&mut terminal, &event, &mut app);
                    assert!(frame.rendered);
                    times.push(frame.elapsed.as_micros());
                    bytes.push(frame.ansi_bytes);
                }
                times.sort();
                bytes.sort();
                eprintln!(
                    "markdown={md} zen={zen} {kind}: p95 {} us, {} bytes",
                    times[37], bytes[37]
                );
                assert!(bytes[37] <= 600, "{bytes:?}");
                if !cfg!(debug_assertions) {
                    assert!(times[37] <= 8000);
                }
            }
        }
    }
}

fn release_down() -> Event {
    Event::Key(KeyEvent::new_with_kind(
        KeyCode::Down,
        KeyModifiers::NONE,
        KeyEventKind::Release,
    ))
}

fn mouse_moved() -> Event {
    Event::Mouse(MouseEvent {
        kind: MouseEventKind::Moved,
        column: 20,
        row: 10,
        modifiers: KeyModifiers::NONE,
    })
}

#[test]
fn tier1_exhaustive_surface_registry_covers_all_19_unique_surfaces_and_budgets() {
    assert_eq!(ALL_SURFACES.len(), 19);
    for (i, a) in ALL_SURFACES.iter().enumerate() {
        for b in &ALL_SURFACES[i + 1..] {
            assert_ne!(a, b, "duplicate surface in ALL_SURFACES: {a:?}");
        }
    }

    let expected_screens = [
        Screen::Agents,
        Screen::Tree,
        Screen::Worktrees,
        Screen::Files,
        Screen::Repos,
        Screen::Network,
        Screen::Contribute,
        Screen::Settings,
        Screen::Projects,
        Screen::Bookmarks,
        Screen::Commit,
        Screen::Log,
        Screen::Branches,
    ];
    for screen in expected_screens {
        let s = LatencySurface::Screen(screen);
        assert!(ALL_SURFACES.contains(&s), "missing screen {screen:?}");
        assert!(surface_spec(s).strict_in_w1, "{screen:?} must be strict");
    }
    for mode in [
        PreviewMode::Live,
        PreviewMode::Split,
        PreviewMode::Source,
        PreviewMode::Reading,
    ] {
        let s = LatencySurface::MarkdownMode(mode);
        assert!(ALL_SURFACES.contains(&s), "missing mode {mode:?}");
        assert!(
            surface_spec(s).strict_in_w1,
            "Markdown {mode:?} strict timing unlocked in W5"
        );
    }
    for overlay in [OverlaySurface::Viewer, OverlaySurface::DiffViewer] {
        let s = LatencySurface::Overlay(overlay);
        assert!(ALL_SURFACES.contains(&s), "missing overlay {overlay:?}");
        assert!(surface_spec(s).strict_in_w1, "{overlay:?} must be strict");
    }

    for &surface in ALL_SURFACES {
        let spec = surface_spec(surface);
        assert!(!spec.name.is_empty(), "empty name for {surface:?}");
        assert!(spec.max_nav_bytes > 0, "zero byte budget for {surface:?}");
        assert!(spec.max_p95_ms > 0.0, "zero ms budget for {surface:?}");
    }
}

#[test]
fn tier1_ghost_events_zero_redraw_and_files_down_within_ssh_byte_budget() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    for i in 0..40 {
        std::fs::write(root.join(format!("f{i:02}.txt")), "hello\n").unwrap();
    }
    let md = root.join("doc.md");
    std::fs::write(&md, "# Title\n\nParagraph line\n").unwrap();

    let mut app = WorkspaceApp::new(Screen::Files, None, root.clone(), None, true);
    app.files.visible_probe_requests(&mut app.prober);
    let entries: Vec<(std::path::PathBuf, bool)> = (0..40)
        .map(|i| (root.join(format!("f{i:02}.txt")), false))
        .collect();
    app.files
        .apply_probe_updates(ProbeOwner::FilesLeft, Update::Files(entries, false));

    let mut term = new_measured_terminal(120, 36);
    let first = measure_frame(&mut term, &mut app);
    assert!(first.sync_balanced, "CSI 2026 must be balanced");
    assert!(first.flushes >= 1, "frame must flush output");

    let rel = release_down();
    let mov = mouse_moved();

    let m_rel = measure_event_and_frame(&mut term, &rel, &mut app);
    assert!(!m_rel.rendered && m_rel.dirty_cells == 0 && m_rel.ansi_bytes == 0);
    let m_mov = measure_event_and_frame(&mut term, &mov, &mut app);
    assert!(!m_mov.rendered && m_mov.dirty_cells == 0 && m_mov.ansi_bytes == 0);

    let down = Event::Key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    let m_down = measure_event_and_frame(&mut term, &down, &mut app);
    assert!(m_down.rendered && m_down.dirty_cells > 0);
    assert!(
        m_down.ansi_bytes <= 600,
        "Files Down exceeded 600 B SSH budget: {} B",
        m_down.ansi_bytes
    );

    let _ = app.open_editor(files_bridge::Origin::Files, md, None);
    let ed_first = measure_frame(&mut term, &mut app);
    assert!(ed_first.sync_balanced);
    assert!(app.last_draw_skipped_background());

    let ed_rel = measure_event_and_frame(&mut term, &rel, &mut app);
    assert!(!ed_rel.rendered && ed_rel.dirty_cells == 0 && ed_rel.ansi_bytes == 0);
    let ed_mov = measure_event_and_frame(&mut term, &mov, &mut app);
    assert!(!ed_mov.rendered && ed_mov.dirty_cells == 0 && ed_mov.ansi_bytes == 0);
}

#[test]
fn tier1_commit_and_log_ghost_events_and_nav_message_byte_budgets() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = WorkspaceApp::new(Screen::Commit, None, dir.path().to_path_buf(), None, true);
    app.commit.seed_for_cache_test();
    let mut term = new_measured_terminal(120, 36);
    let _ = measure_frame(&mut term, &mut app);

    let rel = release_down();
    let mov = mouse_moved();
    let c_rel = measure_event_and_frame(&mut term, &rel, &mut app);
    assert!(!c_rel.rendered && c_rel.dirty_cells == 0 && c_rel.ansi_bytes == 0);
    let c_mov = measure_event_and_frame(&mut term, &mov, &mut app);
    assert!(!c_mov.rendered && c_mov.dirty_cells == 0 && c_mov.ansi_bytes == 0);

    let down = Event::Key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    // Leave the section header before measuring steady-state file navigation.
    let _ = measure_event_and_frame(&mut term, &down, &mut app);
    let c_down = measure_event_and_frame(&mut term, &down, &mut app);
    assert!(c_down.rendered && c_down.dirty_cells > 0);
    assert!(
        c_down.ansi_bytes <= 600,
        "Commit Down exceeded 600 B budget: {} B",
        c_down.ansi_bytes
    );

    app.commit.focus_message();
    let _ = measure_frame(&mut term, &mut app);
    let char_a = Event::Key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE));
    let c_msg = measure_event_and_frame(&mut term, &char_a, &mut app);
    assert!(c_msg.rendered && c_msg.dirty_cells > 0);
    assert!(
        c_msg.ansi_bytes <= 450,
        "Commit Message Char exceeded 450 B budget: {} B",
        c_msg.ansi_bytes
    );

    app.active = Screen::Log;
    let git = |args: &[&str]| {
        assert!(
            std::process::Command::new("git")
                .current_dir(dir.path())
                .args([
                    "-c",
                    "user.name=Test",
                    "-c",
                    "user.email=test@example.invalid",
                    "-c",
                    "commit.gpgsign=false",
                ])
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    };
    git(&["init", "-q", "-b", "main"]);
    for i in 0..5 {
        git(&["commit", "--allow-empty", "-qm", &format!("change {i}")]);
    }
    git(&["tag", "release"]);
    app.log.load_sync_for_test(dir.path());
    let _ = measure_frame(&mut term, &mut app);
    let l_rel = measure_event_and_frame(&mut term, &rel, &mut app);
    assert!(!l_rel.rendered && l_rel.dirty_cells == 0 && l_rel.ansi_bytes == 0);
    let l_mov = measure_event_and_frame(&mut term, &mov, &mut app);
    assert!(!l_mov.rendered && l_mov.dirty_cells == 0 && l_mov.ansi_bytes == 0);

    // Leave tagged HEAD before measuring navigation between ordinary commits.
    let _ = measure_event_and_frame(&mut term, &down, &mut app);
    let l_down = measure_event_and_frame(&mut term, &down, &mut app);
    assert!(l_down.rendered && l_down.dirty_cells > 0);
    assert!(
        l_down.ansi_bytes <= 600,
        "Log Down exceeded 600 B budget: {} B",
        l_down.ansi_bytes
    );
}

#[test]
fn tier1_branches_async_switch_down_budget_and_real_paging() {
    let dir = tempfile::tempdir().unwrap();
    let git = |args: &[&str]| {
        assert!(
            std::process::Command::new("git")
                .current_dir(dir.path())
                .args([
                    "-c",
                    "user.name=Test",
                    "-c",
                    "user.email=test@example.invalid",
                    "-c",
                    "commit.gpgsign=false",
                ])
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    };
    git(&["init", "-q", "-b", "main"]);
    std::fs::write(dir.path().join("a.txt"), "hello\n").unwrap();
    git(&["add", "."]);
    git(&["commit", "-qm", "init"]);
    for i in 0..30 {
        git(&["branch", &format!("feat/b-{i:02}")]);
    }

    let mut app = WorkspaceApp::new(Screen::Log, None, dir.path().to_path_buf(), None, true);
    let mut term = new_measured_terminal(120, 36);
    let _ = measure_frame(&mut term, &mut app);

    let parent = Event::Key(KeyEvent::new(
        KeyCode::Char(Screen::Worktrees.digit()),
        KeyModifiers::ALT,
    ));
    let _ = measure_event_and_frame(&mut term, &parent, &mut app);
    let m_sw = measure_event_and_frame(&mut term, &parent, &mut app);
    assert!(m_sw.rendered);
    assert_eq!(app.active, Screen::Branches);
    assert!(
        app.branches.is_loading(),
        "Branches tab switch must load asynchronously"
    );

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while std::time::Instant::now() < deadline {
        if app.branches.poll() && !app.branches.is_loading() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(app.branches.inventory.is_some());
    let _ = measure_frame(&mut term, &mut app);

    let down = Event::Key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    let b_down = measure_event_and_frame(&mut term, &down, &mut app);
    assert!(b_down.rendered && b_down.dirty_cells > 0);
    assert!(
        b_down.ansi_bytes <= 600,
        "Branches Down exceeded 600 B budget: {} B",
        b_down.ansi_bytes
    );

    let before_sel = app.branches.selected_ref.clone();
    let pgdn = Event::Key(KeyEvent::new(KeyCode::PageDown, KeyModifiers::NONE));
    let m_pg = measure_event_and_frame(&mut term, &pgdn, &mut app);
    assert!(
        m_pg.rendered && m_pg.dirty_cells > 0,
        "Branches PageDown must update cells"
    );
    assert_ne!(
        app.branches.selected_ref, before_sel,
        "Branches PageDown must advance selected_ref"
    );
}

#[test]
fn tier1_viewer_2mib_down_and_diff_viewer_paging() {
    let dir = tempfile::tempdir().unwrap();
    let left_dir = dir.path().join("left");
    let right_dir = dir.path().join("right");
    std::fs::create_dir_all(&left_dir).unwrap();
    std::fs::create_dir_all(&right_dir).unwrap();

    // 2 MiB text file for F3 Viewer Down.
    let big_path = left_dir.join("big.txt");
    let line = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcde\n";
    std::fs::write(&big_path, line.repeat(32_768)).unwrap();

    // 200-line differing pair for DiffViewer PageDown.
    let a: String = (0..200).map(|i| format!("row-{i:03}-old\n")).collect();
    let b: String = (0..200).map(|i| format!("row-{i:03}-new\n")).collect();
    let same_left = left_dir.join("same.txt");
    std::fs::write(&same_left, a).unwrap();
    std::fs::write(right_dir.join("same.txt"), b).unwrap();

    let mut app = WorkspaceApp::new(Screen::Files, None, left_dir.clone(), None, true);
    assert!(app.files.retarget_dual(left_dir.clone(), right_dir));
    app.files.visible_probe_requests(&mut app.prober);
    app.files.apply_probe_updates(
        ProbeOwner::FilesLeft,
        Update::Files(vec![(big_path, false), (same_left, false)], false),
    );

    let mut term = new_measured_terminal(120, 36);
    let _ = measure_frame(&mut term, &mut app);

    // Move past `..` onto `big.txt`, open F3 Viewer asynchronously, wait until ready, then step Down.
    let down = Event::Key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    let _ = measure_event_and_frame(&mut term, &down, &mut app);
    let f3 = Event::Key(KeyEvent::new(KeyCode::F(3), KeyModifiers::NONE));
    let m_open = measure_event_and_frame(&mut term, &f3, &mut app);
    assert!(m_open.rendered && m_open.sync_balanced);
    assert!(app.files.is_busy(), "F3 must launch async Viewer load");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while app.files.is_busy() && std::time::Instant::now() < deadline {
        let _ = app.files.tick();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(
        !app.files.is_busy() && app.files.captures(),
        "F3 Viewer must finish loading and capture input before Down"
    );
    let _ = measure_frame(&mut term, &mut app);
    let m_vdown = measure_event_and_frame(&mut term, &down, &mut app);
    assert!(
        m_vdown.rendered && m_vdown.dirty_cells > 0 && m_vdown.sync_balanced,
        "2 MiB Viewer Down must scroll and render cleanly"
    );

    // Close Viewer (Esc), step Down onto `same.txt`, open DiffViewer, and press PageDown.
    let esc = Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    let _ = measure_event_and_frame(&mut term, &esc, &mut app);
    assert!(!app.files.captures(), "Esc must close Viewer modal");
    let _ = measure_event_and_frame(&mut term, &down, &mut app);
    app.files.open_diff_for_selected_pair();
    app.files.wait_diff();
    assert!(app.files.captures(), "DiffViewer modal must capture input");
    let _ = measure_frame(&mut term, &mut app);
    let pgdn = Event::Key(KeyEvent::new(KeyCode::PageDown, KeyModifiers::NONE));
    let m_dpg = measure_event_and_frame(&mut term, &pgdn, &mut app);
    assert!(
        m_dpg.rendered && m_dpg.dirty_cells > 0 && m_dpg.sync_balanced,
        "DiffViewer PageDown must advance visible diff rows"
    );
}

use super::*;
use rat_salsa::Control;
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    terminal::{Terminal, TerminalOptions, Viewport},
};
use ratatui_crossterm::{
    CrosstermBackend,
    crossterm::event::{
        Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, ModifierKeyCode, MouseButton,
        MouseEvent, MouseEventKind,
    },
};

#[test]
fn w1_coalesce_batch_collapses_resize_and_moved_while_keeping_keys_and_shift_releases() {
    let shift_press = Event::Key(KeyEvent::new_with_kind(
        KeyCode::Modifier(ModifierKeyCode::LeftShift),
        KeyModifiers::SHIFT,
        KeyEventKind::Press,
    ));
    let shift_rel = Event::Key(KeyEvent::new_with_kind(
        KeyCode::Modifier(ModifierKeyCode::LeftShift),
        KeyModifiers::NONE,
        KeyEventKind::Release,
    ));
    let char_a = Event::Key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE));
    let char_b = Event::Key(KeyEvent::new(KeyCode::Char('b'), KeyModifiers::NONE));
    let moved = |col| {
        Event::Mouse(MouseEvent {
            kind: MouseEventKind::Moved,
            column: col,
            row: 3,
            modifiers: KeyModifiers::NONE,
        })
    };
    let click = Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: 4,
        row: 4,
        modifiers: KeyModifiers::NONE,
    });

    let batch = vec![
        Event::Resize(80, 24),
        Event::Resize(100, 30),
        Event::Resize(120, 36),
        moved(1),
        moved(2),
        moved(9),
        char_a.clone(),
        char_b.clone(),
        shift_press.clone(),
        shift_rel.clone(),
        click.clone(),
    ];

    let out = event_loop::coalesce_batch(batch);
    assert_eq!(out.len(), 7);
    assert_eq!(out[0], Event::Resize(120, 36));
    assert_eq!(out[1], moved(9));
    assert_eq!(out[2], char_a);
    assert_eq!(out[3], char_b);
    assert_eq!(out[4], shift_press);
    assert_eq!(out[5], shift_rel);
    assert_eq!(out[6], click);
}

#[test]
fn w1_draw_framed_csi2026_wraps_frame_in_sync_output_markers() {
    use std::{cell::RefCell, io, rc::Rc};

    #[derive(Clone, Default)]
    struct SharedBuf(Rc<RefCell<Vec<u8>>>);
    impl io::Write for SharedBuf {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.borrow_mut().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let dir = tempfile::tempdir().unwrap();
    let mut app = WorkspaceApp::new(Screen::Files, None, dir.path().to_path_buf(), None, true);
    let capture = SharedBuf::default();
    let backend = CrosstermBackend::new(capture.clone());
    let mut terminal = Terminal::with_options(
        backend,
        TerminalOptions {
            viewport: Viewport::Fixed(Rect::new(0, 0, 80, 24)),
        },
    )
    .unwrap();
    event_loop::draw_framed_csi2026(&mut terminal, &mut app).unwrap();
    let bytes = capture.0.borrow();
    assert!(bytes.starts_with(b"\x1b[?2026h"), "missing CSI 2026 begin");
    assert!(bytes.ends_with(b"\x1b[?2026l"), "missing CSI 2026 end");
}

#[test]
fn w1_g2_and_g4_guards_drop_ghost_events_preserve_hits_keep_double_shift_and_skip_occluded_draw() {
    let dir = tempfile::tempdir().unwrap();
    let md = dir.path().join("note.md");
    std::fs::write(&md, "# Hello\n\nBody line\n").unwrap();
    let mut app = WorkspaceApp::new(Screen::Files, None, dir.path().to_path_buf(), None, true);

    let area = Rect::new(0, 0, 100, 30);
    let mut buf = Buffer::empty(area);
    shell::draw(area, &mut buf, &mut app);
    assert!(!app.last_draw_skipped_background());
    let tab_col = (0..100)
        .find(|&x| app.mouse.hits.hit(x, 1).is_some())
        .expect("chrome row 1 must expose at least one tab hit target");
    let expected_hit = app.mouse.hits.hit(tab_col, 1);

    let moved = Event::Mouse(MouseEvent {
        kind: MouseEventKind::Moved,
        column: 10,
        row: 5,
        modifiers: KeyModifiers::NONE,
    });
    let rel_down = Event::Key(KeyEvent::new_with_kind(
        KeyCode::Down,
        KeyModifiers::NONE,
        KeyEventKind::Release,
    ));

    // Files screen via real dispatcher: Release and Moved must return Continue and keep hit map intact.
    assert!(matches!(
        event_loop::dispatch_terminal_event(&rel_down, &mut app).unwrap(),
        Control::Continue
    ));
    assert!(matches!(
        event_loop::dispatch_terminal_event(&moved, &mut app).unwrap(),
        Control::Continue
    ));
    assert_eq!(
        app.mouse.hits.hit(tab_col, 1),
        expected_hit,
        "ignored Release/Moved must not wipe chrome hit targets"
    );

    // Open full-screen Markdown editor.
    let _ = app.open_editor(files_bridge::Origin::Files, md, None);
    assert!(app.file_edit_open());

    // G2 in open editor: Release and Moved must return Control::Continue.
    assert!(matches!(
        event_loop::dispatch_terminal_event(&rel_down, &mut app).unwrap(),
        Control::Continue
    ));
    assert!(matches!(
        event_loop::dispatch_terminal_event(&moved, &mut app).unwrap(),
        Control::Continue
    ));

    // G4: shell::draw skips occluded background while preserving top overlays (help).
    app.help.open = true;
    shell::draw(area, &mut buf, &mut app);
    assert!(app.last_draw_skipped_background());
    let rendered: String = (0..30)
        .flat_map(|y| (0..100).map(move |x| (x, y)))
        .map(|(x, y)| buf[(x, y)].symbol())
        .collect();
    assert!(
        rendered.contains("Help") || rendered.contains("Справка"),
        "top help overlay must still render over full-screen editor"
    );
    app.help.open = false;

    // DoubleShift must still open Quick Open (Shift Release preserved for detector).
    let shift_press = Event::Key(KeyEvent::new_with_kind(
        KeyCode::Modifier(ModifierKeyCode::LeftShift),
        KeyModifiers::SHIFT,
        KeyEventKind::Press,
    ));
    let shift_rel = Event::Key(KeyEvent::new_with_kind(
        KeyCode::Modifier(ModifierKeyCode::LeftShift),
        KeyModifiers::NONE,
        KeyEventKind::Release,
    ));
    let _ = event_loop::dispatch_terminal_event(&shift_press, &mut app).unwrap();
    let _ = event_loop::dispatch_terminal_event(&shift_rel, &mut app).unwrap();
    let _ = event_loop::dispatch_terminal_event(&shift_press, &mut app).unwrap();
    let res = event_loop::dispatch_terminal_event(&shift_rel, &mut app).unwrap();
    assert!(matches!(res, Control::Changed));
    assert!(app.navigation_open());
}

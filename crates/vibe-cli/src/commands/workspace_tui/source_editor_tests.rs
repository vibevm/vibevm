#![deny(unsafe_code)]
use std::{
    fs,
    sync::{Arc, Mutex},
};

use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{Event, KeyCode as K, KeyEvent, KeyModifiers as M};
use tempfile::tempdir;

use super::{SourceEditor, SourceEditorOutcome};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        settings::ui_prefs::{EditorPrefs, MinimapStylePref, MinimapWidthPref},
        theme::{PaletteName, Theme, Tier},
        ui::editor::{EditorPosition, HistoryEvent, HistorySink, MinimapStyle},
    },
    workspace_tui::{Screen, WorkspaceApp, files_bridge::Origin},
};

struct SpySink(Arc<Mutex<Vec<HistoryEvent>>>);

impl HistorySink for SpySink {
    fn record(&self, event: HistoryEvent) {
        self.0.lock().expect("lock").push(event);
    }
}

fn key_ev(code: K, modifiers: M) -> Event {
    Event::Key(KeyEvent::new(code, modifiers))
}

#[test]
fn f4_opens_source_editor_persists_minimap_toggle_nav_stack_and_history_sink() {
    let dir = tempdir().expect("tempdir");
    let demo = dir.path().join("demo.rs");
    let other = dir.path().join("other.rs");
    let binary = dir.path().join("bin.dat");
    fs::write(&demo, "fn main() {}\nlet x = 1;\n").expect("demo");
    fs::write(&other, "fn other() {}\n").expect("other");
    fs::write(&binary, b"\x00ELF\x01\x02\x00\x00").expect("bin");

    let events = Arc::new(Mutex::new(Vec::new()));
    let mut app = WorkspaceApp::new(Screen::Files, None, dir.path().to_path_buf(), None, true);
    app.set_history_sink(Arc::new(SpySink(Arc::clone(&events))));
    app.set_editor_prefs_for_test(EditorPrefs {
        minimap_style: MinimapStylePref::Braille,
        minimap_width: MinimapWidthPref::Normal,
        minimap_visible: true,
        prefer_external: false,
        column_width: 78,
        zen_focus_dim: false,
        page: Default::default(),
    });

    // Binary file is refused by built-in source editor with clear notice.
    let _ = app.open_at(Origin::Files, binary, None);
    assert!(!app.file_edit_open());
    assert!(
        app.files_status_text()
            .to_ascii_lowercase()
            .contains("binary")
    );

    // Open demo.rs at line 1 col 4 via open_at.
    let start_pos = EditorPosition {
        line: 1,
        col: 4,
        scroll_top: 0,
        view_mode: 0,
    };
    let _ = app.open_at(Origin::Files, demo.clone(), Some(start_pos));
    assert!(app.file_edit_open());
    assert_eq!(app.active_editor_path().as_deref(), Some(demo.as_path()));
    assert_eq!(
        app.active_editor_minimap_style(),
        Some(MinimapStyle::Braille)
    );
    assert_eq!(app.active_editor_minimap_visible(), Some(true));

    // Alt+V toggles minimap visibility while preserving Braille style.
    app.edit_event(&key_ev(K::Char('v'), M::ALT), false);
    assert_eq!(app.active_editor_minimap_visible(), Some(false));
    assert_eq!(
        app.active_editor_minimap_style(),
        Some(MinimapStyle::Braille)
    );
    app.edit_event(&key_ev(K::Char('v'), M::ALT), false);
    assert_eq!(app.active_editor_minimap_visible(), Some(true));

    // Edit and save via Ctrl+S records Opened + Saved in HistorySink.
    app.edit_event(&key_ev(K::Char('Z'), M::NONE), false);
    app.edit_event(&key_ev(K::Char('s'), M::CONTROL), false);
    let saved_disk = fs::read_to_string(&demo).expect("read saved");
    assert!(saved_disk.contains('Z'));
    {
        let recorded = events.lock().expect("lock");
        assert!(
            recorded
                .iter()
                .any(|e| matches!(e, HistoryEvent::Opened { .. }))
        );
        assert!(
            recorded
                .iter()
                .any(|e| matches!(e, HistoryEvent::Saved { bytes:Some(raw), .. } if raw.as_ref()==saved_disk.as_bytes()))
        );
    }

    // Open other.rs -> NavigationStack Back returns to demo.rs, Forward returns to other.rs.
    let _ = app.open_at(Origin::Files, other.clone(), None);
    assert_eq!(app.active_editor_path().as_deref(), Some(other.as_path()));
    assert!(app.navigate_editor_back());
    assert_eq!(app.active_editor_path().as_deref(), Some(demo.as_path()));
    assert!(app.navigate_editor_forward());
    assert_eq!(app.active_editor_path().as_deref(), Some(other.as_path()));
}

#[test]
fn source_editor_f9_menu_find_goto_and_render_t3_t0() {
    let mut ed = SourceEditor::from_text(
        "alpha 1\nbeta 2\nalpha 3\n",
        "sample.rs",
        UiLang::En,
        EditorPrefs {
            minimap_style: MinimapStylePref::Braille,
            minimap_width: MinimapWidthPref::Normal,
            minimap_visible: true,
            prefer_external: false,
            column_width: 78,
            zen_focus_dim: false,
            page: Default::default(),
        },
        false,
    );

    // F9 menu shows Minimap toggle and its Alt+V shortcut label.
    let _ = ed.handle_key(KeyEvent::new(K::F(9), M::NONE));
    let area = Rect::new(0, 0, 120, 36);
    let t3 = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let mut buf = Buffer::empty(area);
    ed.render(area, &mut buf, &t3);
    let menu_text: String = (0..area.height)
        .map(|y| {
            (0..area.width)
                .map(|x| buf[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(menu_text.contains("Minimap"));
    assert!(menu_text.contains("Alt+V"));
    let _ = ed.handle_key(KeyEvent::new(K::Esc, M::NONE));

    // Ctrl+G goto line 2 (1-based) moves cursor to line index 1.
    let _ = ed.handle_key(KeyEvent::new(K::Char('g'), M::CONTROL));
    let _ = ed.handle_key(KeyEvent::new(K::Char('2'), M::NONE));
    let _ = ed.handle_key(KeyEvent::new(K::Enter, M::NONE));
    assert_eq!(ed.position().line, 1);

    // Ctrl+F finds "alpha" after line 1 -> jumps to line index 2.
    let _ = ed.handle_key(KeyEvent::new(K::Char('f'), M::CONTROL));
    for ch in "alpha".chars() {
        let _ = ed.handle_key(KeyEvent::new(K::Char(ch), M::NONE));
    }
    assert_eq!(ed.position().line, 2);
    let _ = ed.handle_key(KeyEvent::new(K::Enter, M::NONE));
    assert_eq!(ed.position().line, 0);
    assert_eq!(
        ed.handle_key(KeyEvent::new(K::Esc, M::NONE)),
        SourceEditorOutcome::Keep
    );

    assert_eq!(ed.position().line, 1);

    // T0 render succeeds cleanly on 80x24.
    let t0 = Theme::new(PaletteName::MisanthropicDark, Tier::T0);
    let small = Rect::new(0, 0, 80, 24);
    let mut buf_t0 = Buffer::empty(small);
    ed.render(small, &mut buf_t0, &t0);
}

impl Default for EditorPrefs {
    fn default() -> Self {
        Self {
            minimap_style: MinimapStylePref::Braille,
            minimap_width: MinimapWidthPref::Normal,
            minimap_visible: true,
            prefer_external: false,
            column_width: 78,
            zen_focus_dim: false,
            page: Default::default(),
        }
    }
}

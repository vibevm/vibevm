use ratatui_crossterm::crossterm::event::{KeyCode, KeyModifiers};

use super::{KeyStroke, Keymap};
use crate::commands::tree::tui::ui::editor::{
    clipboard::{
        ClipboardBridge, ClipboardMode, OSC52_MAX_BYTES, format_osc52, sanitize_paste, select_mode,
    },
    command::{EditorCommand, EditorPosition},
};

#[test]
fn keymap_dispatches_defaults_and_supports_custom_bind_and_unbind() {
    let mut map = Keymap::default_editor();
    assert_eq!(
        map.resolve(KeyStroke {
            code: KeyCode::Char('s'),
            modifiers: KeyModifiers::CONTROL,
        }),
        Some(EditorCommand::Save)
    );
    assert_eq!(
        map.resolve(KeyStroke {
            code: KeyCode::Char('z'),
            modifiers: KeyModifiers::CONTROL,
        }),
        Some(EditorCommand::Undo)
    );
    assert!(map.shortcut_label(EditorCommand::Save).is_some());

    let custom = KeyStroke {
        code: KeyCode::Char('m'),
        modifiers: KeyModifiers::ALT,
    };
    map.bind(custom, EditorCommand::ToggleMinimap);
    assert_eq!(map.resolve(custom), Some(EditorCommand::ToggleMinimap));
    map.unbind(custom);
    assert_eq!(map.resolve(custom), None);

    let pos = EditorPosition {
        line: 12,
        col: 4,
        scroll_top: 8,
        view_mode: 1,
    };
    assert_eq!(pos.line, 12);
    assert_eq!(pos.scroll_top, 8);
}

#[test]
fn clipboard_selects_mode_formats_bounded_osc52_and_sanitizes_paste() {
    assert_eq!(select_mode(true, false), ClipboardMode::Osc52);
    assert_eq!(select_mode(false, true), ClipboardMode::System);
    assert_eq!(select_mode(false, false), ClipboardMode::InternalOnly);

    assert_eq!(format_osc52(""), None);
    let seq = format_osc52("hello").expect("osc52");
    assert!(seq.starts_with("\x1b]52;c;"));
    assert!(seq.ends_with('\x07'));

    let huge = "a".repeat(OSC52_MAX_BYTES + 1000);
    let bounded = format_osc52(&huge).expect("bounded osc52");
    assert!(bounded.len() <= OSC52_MAX_BYTES * 2);

    let cleaned = sanitize_paste("a\r\nb\x00c\x07\td", 64);
    assert_eq!(cleaned, "a\nbc\td");
    assert_eq!(sanitize_paste("abcdef", 4), "abcd");
    assert!(!sanitize_paste("ok\x1b[31m!", 64).contains('\x1b'));

    let mut bridge = ClipboardBridge::new(ClipboardMode::InternalOnly);
    assert_eq!(bridge.copy("snippet"), None);
    assert_eq!(bridge.paste().as_deref(), Some("snippet"));
}

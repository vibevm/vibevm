#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::theme::Theme;
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

fn editor(text: &str) -> MarkdownEditor {
    let mut editor = MarkdownEditor::new(text, "Test", UiLang::En);
    editor.width_mode = EditorWidthMode::CenteredColumn;
    editor.column_width = 78;
    editor
}
fn press(editor: &mut MarkdownEditor, c: char, modifiers: KeyModifiers) -> EditorOutcome {
    editor.handle_key(KeyEvent::new(KeyCode::Char(c), modifiers))
}
fn mouse(kind: MouseEventKind, x: u16, y: u16) -> MouseEvent {
    MouseEvent {
        kind,
        column: x,
        row: y,
        modifiers: KeyModifiers::NONE,
    }
}

#[test]
fn width_shortcuts_are_local_clamped_and_do_not_dirty_document() {
    let mut editor = editor("unchanged");
    press(&mut editor, 'u', KeyModifiers::ALT);
    assert_eq!(editor.width_mode, EditorWidthMode::FitToScreen);
    for _ in 0..50 {
        press(&mut editor, ']', KeyModifiers::ALT);
    }
    assert_eq!(editor.column_width, 160);
    for _ in 0..50 {
        press(&mut editor, '-', KeyModifiers::CONTROL);
    }
    assert_eq!(editor.column_width, 40);
    assert_eq!(editor.width_mode, EditorWidthMode::CenteredColumn);
    assert!(!editor.is_dirty());
}

#[test]
fn editor_clears_entire_workspace_including_margins_and_chrome() {
    for (width, height) in [(80, 24), (160, 40), (1, 1)] {
        let area = Rect::new(4, 3, width, height);
        let mut buf = Buffer::empty(area);
        for cell in &mut buf.content {
            cell.set_symbol("Ж");
        }
        let mut editor = editor("caption");
        editor.render(area, &mut buf, &Theme::default());
        assert!(!buf.content.iter().any(|cell| cell.symbol() == "Ж"));
    }
}

#[test]
fn unicode_cursor_click_uses_visual_cells_and_wraps() {
    let area = Rect::new(0, 0, 80, 24);
    let mut buf = Buffer::empty(area);
    let mut editor = editor("я界x");
    editor.mode = PreviewMode::Source;
    editor.render(area, &mut buf, &Theme::default());
    let (rect, _, _) = *editor
        .mouse_cells
        .iter()
        .find(|(_, row, col)| *row == 0 && *col == 2)
        .unwrap();
    editor.handle_mouse(mouse(
        MouseEventKind::Down(MouseButton::Left),
        rect.x,
        rect.y,
    ));
    assert_eq!((editor.cursor_row, editor.cursor_col), (0, 2));
}

#[test]
fn footer_save_and_dirty_close_use_same_outcomes_as_keyboard() {
    let area = Rect::new(0, 0, 160, 40);
    let mut buf = Buffer::empty(area);
    let mut editor = editor("caption");
    editor.render(area, &mut buf, &Theme::default());
    let (rect, _) = *editor
        .mouse_keys
        .iter()
        .find(|(_, key)| key.code == KeyCode::F(2))
        .unwrap();
    assert_eq!(
        editor.handle_mouse(mouse(
            MouseEventKind::Down(MouseButton::Left),
            rect.x,
            rect.y
        )),
        EditorOutcome::Accept("caption".into())
    );
    press(&mut editor, '!', KeyModifiers::NONE);
    assert_eq!(
        press(&mut editor, 'w', KeyModifiers::CONTROL),
        EditorOutcome::PromptDiscard
    );
}

#[test]
fn mouse_scroll_does_not_snap_back_to_cursor() {
    let area = Rect::new(0, 0, 80, 24);
    let mut buf = Buffer::empty(area);
    let mut editor = editor(
        &(0..100)
            .map(|i| format!("line {i}"))
            .collect::<Vec<_>>()
            .join("\n"),
    );
    editor.render(area, &mut buf, &Theme::default());
    editor.handle_mouse(mouse(MouseEventKind::ScrollDown, 40, 10));
    editor.render(area, &mut buf, &Theme::default());
    assert_eq!(editor.scroll_row, 3);
    assert_eq!(editor.cursor_row, 0);
}

#[test]
fn standard_link_and_alt_formatting_and_heading_shortcuts() {
    let mut editor = editor("");
    press(&mut editor, 'k', KeyModifiers::CONTROL);
    assert_eq!(editor.value(), "[text](https://)");
    let mut editor = self::editor("word");
    press(&mut editor, '3', KeyModifiers::ALT);
    assert_eq!(editor.value(), "### word");
    press(&mut editor, 't', KeyModifiers::ALT);
    assert!(editor.telegram_mode());
    press(&mut editor, 'e', KeyModifiers::CONTROL);
    assert_eq!(editor.mode(), PreviewMode::Source);
}

#[test]
fn description_compact_switch_keeps_exact_short_pills() {
    use crate::commands::tree::tui::ui::SegmentedSwitch;
    for (file, text) in [("File", "Text"), ("Файл", "Текст")] {
        let area = Rect::new(0, 0, 40, 1);
        let mut buf = Buffer::empty(area);
        SegmentedSwitch::new(vec![file.into(), text.into()])
            .compact()
            .render(area, &mut buf, &Theme::default());
        let row: String = buf.content.iter().map(|cell| cell.symbol()).collect();
        assert!(row.contains(&format!("[{file}] [{text}]")));
    }
}

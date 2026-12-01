use super::*;

fn editor(text: &str) -> MarkdownEditor {
    MarkdownEditor::new(text, "Draft", UiLang::En)
}

fn key(editor: &mut MarkdownEditor, code: KeyCode) -> EditorOutcome {
    editor.handle_key(KeyEvent::new(code, KeyModifiers::NONE))
}

fn ctrl(editor: &mut MarkdownEditor, c: char) -> EditorOutcome {
    editor.handle_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL))
}

#[test]
fn unicode_insert_navigation_delete_and_merge() {
    let mut e = editor("Привет\nмир");
    key(&mut e, KeyCode::End);
    key(&mut e, KeyCode::Char('!'));
    assert_eq!(e.cursor_col, 7);
    key(&mut e, KeyCode::Left);
    key(&mut e, KeyCode::Delete);
    key(&mut e, KeyCode::Right);
    assert_eq!((e.cursor_row, e.cursor_col), (1, 0));
    key(&mut e, KeyCode::Backspace);
    assert_eq!(e.value(), "Приветмир");
    assert_eq!(e.cursor_col, 6);
    key(&mut e, KeyCode::Backspace);
    assert_eq!(e.value(), "Привемир");
    key(&mut e, KeyCode::Home);
    key(&mut e, KeyCode::Left);
    key(&mut e, KeyCode::Backspace);
    assert_eq!(e.cursor_col, 0);
}

#[test]
fn delete_at_end_joins_next_line_and_tab_is_two_spaces() {
    let mut e = editor("я\nты");
    key(&mut e, KeyCode::End);
    key(&mut e, KeyCode::Delete);
    key(&mut e, KeyCode::Tab);
    assert_eq!(e.value(), "я  ты");
    assert_eq!(e.cursor_col, 3);
}

#[test]
fn enter_continues_lists_quotes_and_numbering_then_exits_empty_marker() {
    for (before, after) in [
        ("- один", "- один\n- "),
        ("* один", "* один\n* "),
        ("> один", "> один\n> "),
        ("9. один", "9. один\n10. "),
        ("  - один", "  - один\n  - "),
    ] {
        let mut e = editor(before);
        key(&mut e, KeyCode::End);
        key(&mut e, KeyCode::Enter);
        assert_eq!(e.value(), after);
        key(&mut e, KeyCode::Enter);
        assert_eq!(e.value(), format!("{before}\n"));
    }
}

#[test]
fn enter_splits_unicode_at_caret_without_copying_unreached_prefix() {
    let mut e = editor("- привет");
    key(&mut e, KeyCode::Right);
    key(&mut e, KeyCode::Right);
    key(&mut e, KeyCode::Right);
    key(&mut e, KeyCode::Enter);
    assert_eq!(e.value(), "- п\n- ривет");
    let mut e = editor("- text");
    key(&mut e, KeyCode::Enter);
    assert_eq!(e.value(), "\n- text");
}

#[test]
fn unicode_word_jumps_and_cross_line_navigation() {
    let mut e = editor("один два\nтри");
    e.handle_key(KeyEvent::new(KeyCode::Right, KeyModifiers::CONTROL));
    assert_eq!(e.cursor_col, 5);
    e.handle_key(KeyEvent::new(KeyCode::Right, KeyModifiers::CONTROL));
    assert_eq!(e.cursor_col, 8);
    e.handle_key(KeyEvent::new(KeyCode::Left, KeyModifiers::CONTROL));
    assert_eq!(e.cursor_col, 5);
    key(&mut e, KeyCode::Home);
    key(&mut e, KeyCode::Down);
    e.handle_key(KeyEvent::new(KeyCode::Left, KeyModifiers::CONTROL));
    assert_eq!((e.cursor_row, e.cursor_col), (0, 8));
}

#[test]
fn arrows_home_end_and_pages_use_viewport_and_keep_caret_visible() {
    let mut e = editor("long\nя\nthree\nfour\nfive\nsix");
    e.set_viewport(80, 2);
    key(&mut e, KeyCode::End);
    key(&mut e, KeyCode::Down);
    assert_eq!((e.cursor_row, e.cursor_col), (1, 1));
    key(&mut e, KeyCode::PageDown);
    assert_eq!((e.cursor_row, e.scroll_row), (3, 2));
    key(&mut e, KeyCode::PageUp);
    assert_eq!((e.cursor_row, e.scroll_row), (1, 1));
    key(&mut e, KeyCode::Up);
    key(&mut e, KeyCode::Home);
    assert_eq!((e.cursor_row, e.cursor_col, e.scroll_row), (0, 0, 0));
}

#[test]
fn formatting_wraps_unicode_word_and_inserts_placeholders() {
    for (shortcut, delimiter, placeholder) in [
        ('b', "**", "bold"),
        ('i', "*", "italic"),
        ('k', "`", "code"),
    ] {
        let mut e = editor("привет мир");
        key(&mut e, KeyCode::Right);
        ctrl(&mut e, shortcut);
        assert_eq!(e.value(), format!("{delimiter}привет{delimiter} мир"));
        assert_eq!(e.cursor_col, delimiter.len());
        let mut empty = editor("");
        ctrl(&mut empty, shortcut);
        assert_eq!(
            empty.value(),
            format!("{delimiter}{placeholder}{delimiter}")
        );
        assert_eq!(empty.cursor_col, delimiter.len());
    }
}

#[test]
fn headings_cycle_and_link_caret_is_inside_label() {
    let mut e = editor("текст");
    for value in ["# текст", "## текст", "### текст", "текст"] {
        ctrl(&mut e, 'h');
        assert_eq!(e.value(), value);
        assert!(e.cursor_col <= e.lines[0].chars().count());
    }
    let mut e = editor("");
    ctrl(&mut e, 'l');
    assert_eq!(e.value(), "[text](url)");
    assert_eq!(e.cursor_col, 1);
}

#[test]
fn undo_redo_restore_atomic_text_cursor_and_dirty_state() {
    let mut e = editor("- я");
    e.set_viewport(80, 2);
    key(&mut e, KeyCode::End);
    let original = e.snapshot();
    key(&mut e, KeyCode::Enter);
    let changed = e.snapshot();
    ctrl(&mut e, 'z');
    assert_eq!(e.snapshot(), original);
    assert!(!e.is_dirty());
    ctrl(&mut e, 'y');
    assert_eq!(e.snapshot(), changed);
    ctrl(&mut e, 'z');
    e.handle_key(KeyEvent::new(
        KeyCode::Char('Z'),
        KeyModifiers::CONTROL | KeyModifiers::SHIFT,
    ));
    assert_eq!(e.snapshot(), changed);
    ctrl(&mut e, 'z');
    key(&mut e, KeyCode::Char('!'));
    assert!(e.redo.is_empty());
}

#[test]
fn history_is_bounded_and_navigation_does_not_create_entries() {
    let mut e = editor("");
    for _ in 0..100 {
        key(&mut e, KeyCode::Char('я'));
    }
    assert_eq!(e.undo.len(), 64);
    key(&mut e, KeyCode::Left);
    assert_eq!(e.undo.len(), 64);
    for _ in 0..100 {
        ctrl(&mut e, 'z');
    }
    assert_eq!(e.char_count(), 36);
    assert_eq!(e.redo.len(), 64);
}

#[test]
fn preview_cycle_is_responsive_and_read_only_but_accept_cancel_work() {
    let mut e = editor("one");
    e.set_viewport(119, 3);
    key(&mut e, KeyCode::F(3));
    assert_eq!(e.preview_mode(), PreviewMode::Preview);
    for code in [
        KeyCode::Char('я'),
        KeyCode::Enter,
        KeyCode::Tab,
        KeyCode::Backspace,
        KeyCode::Delete,
    ] {
        key(&mut e, code);
    }
    ctrl(&mut e, 'b');
    ctrl(&mut e, 'z');
    assert_eq!(e.value(), "one");
    assert_eq!(ctrl(&mut e, 's'), EditorOutcome::Accept("one".into()));
    assert_eq!(key(&mut e, KeyCode::Esc), EditorOutcome::Cancel);
    ctrl(&mut e, 'p');
    e.set_viewport(120, 3);
    key(&mut e, KeyCode::F(3));
    assert_eq!(e.mode(), PreviewMode::Split);
    key(&mut e, KeyCode::Char('x'));
    assert_eq!(e.value(), "xone");
    key(&mut e, KeyCode::F(3));
    assert_eq!(e.mode(), PreviewMode::Preview);
    assert_eq!(key(&mut e, KeyCode::Esc), EditorOutcome::PromptDiscard);
    ctrl(&mut e, 'p');
    ctrl(&mut e, 'p');
    e.set_viewport(80, 3);
    assert_eq!(e.mode(), PreviewMode::Preview);
}

#[test]
fn preview_scroll_moves_beyond_source_lines_for_wrapped_rendering() {
    let mut e = editor("one long line");
    e.set_viewport(60, 4);
    ctrl(&mut e, 'p');
    key(&mut e, KeyCode::Down);
    key(&mut e, KeyCode::PageDown);
    assert_eq!(e.preview_scroll, 5);
    key(&mut e, KeyCode::Up);
    key(&mut e, KeyCode::PageUp);
    assert_eq!(e.preview_scroll, 0);
    key(&mut e, KeyCode::End);
    assert_eq!(e.preview_scroll, usize::MAX);
    key(&mut e, KeyCode::Home);
    assert_eq!(e.preview_scroll, 0);
}

#[test]
fn counts_limits_and_discard_outcomes_are_advisory() {
    let mut e = editor("я ты\nмы").with_char_limit(Some(8));
    assert_eq!(e.char_count(), 7);
    assert_eq!(e.word_count(), 3);
    assert_eq!(e.limit_status(), CharacterLimitStatus::Warning);
    key(&mut e, KeyCode::Char('!'));
    assert_eq!(e.limit_status(), CharacterLimitStatus::Warning);
    key(&mut e, KeyCode::Char('!'));
    assert_eq!(e.limit_status(), CharacterLimitStatus::Exceeded);
    assert_eq!(key(&mut e, KeyCode::Esc), EditorOutcome::PromptDiscard);
    assert_eq!(ctrl(&mut e, 's'), EditorOutcome::Accept(e.value()));
    assert_eq!(editor("").limit_status(), CharacterLimitStatus::Normal);
    assert_eq!(
        editor("x").with_char_limit(Some(100)).limit_status(),
        CharacterLimitStatus::Normal
    );
}

#[test]
fn key_releases_and_unrecognized_control_keys_never_insert_text() {
    let mut e = editor("");
    let mut event = KeyEvent::new(KeyCode::Char('я'), KeyModifiers::NONE);
    event.kind = KeyEventKind::Release;
    e.handle_key(event);
    ctrl(&mut e, 'q');
    assert_eq!(e.value(), "");
    assert!(e.undo.is_empty());
}

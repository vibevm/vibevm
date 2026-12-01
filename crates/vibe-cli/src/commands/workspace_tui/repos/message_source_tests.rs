use super::*;

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

#[test]
fn switches_preserve_both_buffers_and_emit_one_flag() {
    let mut source = MessageSource::new("Привет **мир**\nsecond");
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(temp.path().join("caption.md"), "caption").unwrap();
    source.set_base_dir(temp.path().to_path_buf());
    source.file_path = "caption.md".into();
    source.handle(key(KeyCode::Right), UiLang::En);
    let mut values = BTreeMap::new();
    source.append_values(&mut values).unwrap();
    assert!(values.contains_key("message_file"));
    assert!(!values.contains_key("message"));
    source.handle(key(KeyCode::Left), UiLang::Ru);
    source.append_values(&mut values).unwrap();
    assert_eq!(values["message"], "Привет **мир**\nsecond");
    assert!(!values.contains_key("message_file"));
    assert_eq!(source.file_path, "caption.md");
}

#[test]
fn editor_captures_navigation_save_and_dirty_escape() {
    let mut source = MessageSource::new("");
    assert!(source.handle(key(KeyCode::Enter), UiLang::Ru));
    assert!(source.editor_active());
    for c in "Текст 🦀".chars() {
        assert!(source.handle(key(KeyCode::Char(c)), UiLang::Ru));
    }
    assert!(source.handle(key(KeyCode::Esc), UiLang::Ru));
    assert!(source.discard);
    source.handle(key(KeyCode::Enter), UiLang::Ru);
    assert!(!source.discard);
    source.handle(
        KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL),
        UiLang::Ru,
    );
    assert!(!source.editor_active());
    assert_eq!(source.text_buffer, "Текст 🦀");
    source.handle(key(KeyCode::Enter), UiLang::Ru);
    source.handle(key(KeyCode::Char('!')), UiLang::Ru);
    source.handle(key(KeyCode::Esc), UiLang::Ru);
    source.handle(key(KeyCode::Char('d')), UiLang::Ru);
    assert!(!source.editor_active());
    assert_eq!(source.text_buffer, "Текст 🦀");
}

#[test]
fn file_validation_is_bounded_and_keeps_draft() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(temp.path().join("big.md"), vec![b'x'; 65_537]).unwrap();
    let mut source = MessageSource::new("draft");
    source.set_base_dir(temp.path().to_path_buf());
    source.mode = MessageMode::File;
    for path in ["missing.md", "big.md"] {
        source.file_path = path.into();
        assert!(source.append_values(&mut BTreeMap::new()).is_err());
        assert_eq!(source.text_buffer, "draft");
    }
    std::fs::write(temp.path().join("bad.md"), [255]).unwrap();
    source.file_path = "bad.md".into();
    assert!(source.append_values(&mut BTreeMap::new()).is_err());
}

#[test]
fn rendering_clips_and_does_not_read_file() {
    let mut source = MessageSource::new("Первый\nВторой\nТретий");
    source.file_path = "unavailable".into();
    source.mode = MessageMode::File;
    let area = Rect::new(0, 0, 12, 3);
    let mut buf = Buffer::empty(area);
    source.draw(area, &mut buf, &Theme::default(), UiLang::Ru);
    assert!(source.validation.is_none());
    source.draw(
        Rect::new(0, 0, 0, 0),
        &mut buf,
        &Theme::default(),
        UiLang::En,
    );
}

#[test]
fn file_edit_escape_and_repeat_do_not_escape_to_parent() {
    let mut source = MessageSource::new("");
    source.mode = MessageMode::File;
    source.row = 1;
    source.file_path = "old.md".into();
    assert!(source.handle(key(KeyCode::Enter), UiLang::En));
    source.handle(key(KeyCode::Home), UiLang::En);
    source.handle(key(KeyCode::Char('Ж')), UiLang::En);
    assert_eq!(source.file_path, "Жold.md");
    assert!(source.handle(key(KeyCode::Esc), UiLang::En));
    assert_eq!(source.file_path, "old.md");
    let mut repeat = key(KeyCode::Enter);
    repeat.kind = KeyEventKind::Repeat;
    assert!(source.handle(repeat, UiLang::En));
    assert!(source.file_edit.is_none());
    assert!(!source.handle(key(KeyCode::Esc), UiLang::En));
}

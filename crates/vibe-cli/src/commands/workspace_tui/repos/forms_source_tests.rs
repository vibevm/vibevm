use super::*;

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn values(event: FormEvent) -> BTreeMap<String, String> {
    let FormEvent::Submit(action) = event else {
        panic!("expected submitted form")
    };
    action.parts().1.values.clone()
}

#[test]
fn all_caption_forms_preserve_sources_and_capture_editor_save() {
    for kind in [
        ActionKind::Publish,
        ActionKind::Share,
        ActionKind::EditCaption,
    ] {
        let mut form = Form::new(kind, ActionTarget::default(), UiLang::En);
        if let Some(field) = form.fields.iter_mut().find(|f| f.id == "post")
            && let FieldKind::Text { value, .. } = &mut field.kind
        {
            *value = "https://t.me/public".into();
        }
        form.focus = form
            .fields
            .iter()
            .position(|f| f.id == "message_source")
            .unwrap();
        form.handle(key(KeyCode::Enter), UiLang::En);
        assert!(form.message.editor_active());
        for c in "Подпись".chars() {
            form.handle(key(KeyCode::Char(c)), UiLang::En);
        }
        assert!(matches!(
            form.handle(
                KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL),
                UiLang::En
            ),
            FormEvent::Keep
        ));
        assert_eq!(form.message.text_buffer, "Подпись");
        assert!(!form.message.editor_active());
        form.message.file_path = "draft.md".into();
        form.handle(key(KeyCode::Right), UiLang::En);
        form.handle(key(KeyCode::Left), UiLang::En);
        let submitted = values(form.submit(UiLang::En));
        assert_eq!(submitted["message"], "Подпись");
        assert!(!submitted.contains_key("message_file"));
        assert_eq!(form.message.file_path, "draft.md");
    }
}

#[test]
fn export_preserves_both_destinations_and_omits_caption_for_file() {
    let mut form = Form::new(ActionKind::Export, ActionTarget::default(), UiLang::En);
    for field in &mut form.fields {
        if let FieldKind::Text { value, .. } = &mut field.kind {
            match field.id {
                "path" => *value = "access.json".into(),
                "post" => *value = "https://t.me/public".into(),
                _ => {}
            }
        }
    }
    form.message.text_buffer = "caption".into();
    let file = values(form.submit(UiLang::En));
    assert_eq!(file["path"], "access.json");
    assert!(!file.contains_key("post"));
    assert!(!file.contains_key("message"));
    form.focus = 0;
    form.handle(key(KeyCode::Right), UiLang::En);
    let chat = values(form.submit(UiLang::En));
    assert!(!chat.contains_key("path"));
    assert_eq!(chat["post"], "https://t.me/public");
    assert_eq!(chat["message"], "caption");
    form.handle(key(KeyCode::Left), UiLang::En);
    assert_eq!(values(form.submit(UiLang::En))["path"], "access.json");
}

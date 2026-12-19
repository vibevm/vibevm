#![deny(unsafe_code)]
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
    let root = tempfile::tempdir().unwrap();
    for kind in [
        ActionKind::Publish,
        ActionKind::Share,
        ActionKind::EditCaption,
    ] {
        let mut form = Form::new(kind, ActionTarget::default(), UiLang::En);
        if kind == ActionKind::Publish {
            form.defaults = Some(PublishDefaults::open_at(None, root.path(), "", None, &[]));
            form.apply_defaults();
        }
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

#[test]
fn every_generic_field_enter_is_non_submitting_and_buttons_are_reachable() {
    for kind in ActionKind::ALL {
        let mut form = Form::new(kind, ActionTarget::default(), UiLang::En);
        if form.danger.is_some() {
            continue;
        }
        for index in 0..form.fields.len() {
            if !form.field_visible(&form.fields[index]) {
                continue;
            }
            form.focus = index;
            assert!(
                matches!(
                    form.handle(key(KeyCode::Enter), UiLang::En),
                    FormEvent::Keep
                ),
                "{kind:?} field {index}"
            );
            // Return from either a single-line edit or the caption editor.
            if form.message.editor_active() || form.text_edit.is_some() {
                assert!(matches!(
                    form.handle(key(KeyCode::Esc), UiLang::En),
                    FormEvent::Keep
                ));
            }
        }
        form.focus = 0;
        for _ in 0..form.fields.len() + 2 {
            if form.focus == form.fields.len() {
                break;
            }
            form.handle(key(KeyCode::Tab), UiLang::En);
        }
        assert_eq!(form.focus, form.fields.len(), "{kind:?}");
        form.handle(key(KeyCode::Tab), UiLang::En);
        assert_eq!(form.focus, form.fields.len() + 1);
        assert!(matches!(
            form.handle(key(KeyCode::Enter), UiLang::En),
            FormEvent::Cancel
        ));
    }
}

#[test]
fn actual_publish_and_share_only_dispatch_from_ok() {
    let root = tempfile::tempdir().unwrap();
    for kind in [ActionKind::Publish, ActionKind::Share] {
        let mut form = Form::new_in(
            kind,
            ActionTarget::default(),
            UiLang::En,
            root.path(),
            None,
            &[],
        );
        if let Some(field) = form.fields.iter_mut().find(|f| f.id == "post")
            && let FieldKind::Text { value, .. } = &mut field.kind
        {
            *value = "https://t.me/public".into();
        }
        form.focus = form
            .fields
            .iter()
            .position(|f| f.id == "package_dir")
            .unwrap();
        for _ in 0..2 {
            assert!(matches!(
                form.handle(key(KeyCode::Enter), UiLang::En),
                FormEvent::Keep
            ));
        }
        assert!(matches!(
            form.handle(
                KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL),
                UiLang::En
            ),
            FormEvent::Keep
        ));
        form.focus = form.fields.len();
        let mut repeat = key(KeyCode::Enter);
        repeat.kind = KeyEventKind::Repeat;
        assert!(matches!(form.handle(repeat, UiLang::En), FormEvent::Keep));
        let FormEvent::Submit(action) = form.handle(key(KeyCode::Enter), UiLang::En) else {
            panic!("OK must submit {kind:?}");
        };
        assert_eq!(action.parts().0, kind);
    }
}

#[test]
fn text_edit_unicode_navigation_hotkeys_and_nested_escape() {
    let mut form = Form::new(ActionKind::CreateSpot, ActionTarget::default(), UiLang::En);
    for c in "Жabc".chars() {
        form.handle(key(KeyCode::Char(c)), UiLang::En);
    }
    form.handle(key(KeyCode::Home), UiLang::En);
    form.handle(key(KeyCode::Right), UiLang::En);
    form.handle(key(KeyCode::Delete), UiLang::En);
    form.handle(key(KeyCode::Char('!')), UiLang::En);
    assert_eq!(form.fields[0].value(), "Ж!bc");
    form.handle(
        KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL),
        UiLang::En,
    );
    assert_eq!(form.fields[0].value(), "Ж!");
    assert!(matches!(
        form.handle(key(KeyCode::Esc), UiLang::En),
        FormEvent::Keep
    ));
    assert_eq!(form.fields[0].value(), "");
    let mut repeat = key(KeyCode::Esc);
    repeat.kind = KeyEventKind::Repeat;
    assert!(matches!(form.handle(repeat, UiLang::En), FormEvent::Keep));
    assert!(matches!(
        form.handle(key(KeyCode::Esc), UiLang::En),
        FormEvent::Cancel
    ));
}

#[test]
fn caption_discard_overlay_escape_stays_in_editor_then_parent_form() {
    let mut form = Form::new(ActionKind::Share, ActionTarget::default(), UiLang::En);
    form.focus = form
        .fields
        .iter()
        .position(|f| f.id == "message_source")
        .unwrap();
    form.handle(key(KeyCode::Enter), UiLang::En);
    form.handle(key(KeyCode::Char('x')), UiLang::En);
    assert!(matches!(
        form.handle(key(KeyCode::Esc), UiLang::En),
        FormEvent::Keep
    ));
    assert!(matches!(
        form.handle(key(KeyCode::Esc), UiLang::En),
        FormEvent::Keep
    ));
    assert!(form.message.editor_active());
    form.handle(
        KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL),
        UiLang::En,
    );
    assert!(!form.message.editor_active());
    assert_eq!(form.message.text_buffer, "x");
    assert!(matches!(
        form.handle(key(KeyCode::Esc), UiLang::En),
        FormEvent::Cancel
    ));
}

#[test]
fn generic_form_renders_explicit_buttons_in_both_languages() {
    for lang in [UiLang::En, UiLang::Ru] {
        let form = Form::new(ActionKind::Publish, ActionTarget::default(), lang);
        let area = Rect::new(0, 0, 100, 30);
        let mut buf = Buffer::empty(area);
        form.draw(
            area,
            &mut buf,
            &Theme::default(),
            lang,
            &super::super::preview::View::Empty,
            false,
        );
        let text: String = buf.content.iter().map(|cell| cell.symbol()).collect();
        assert!(text.contains(lang.tr("[ OK ]", "[ ОК ]")));
        assert!(text.contains(lang.tr("[ Cancel ]", "[ Отмена ]")));
    }
}

#[test]
fn invalid_submit_has_a_reason_but_no_enter_or_mouse_action() {
    use crate::commands::tree::tui::ui::hit_map::{HitMap, HitTarget};
    let form = Form::new(ActionKind::UpdateMeta, ActionTarget::default(), UiLang::En);
    let area = Rect::new(0, 0, 80, 24);
    let mut buf = Buffer::empty(area);
    let mut hits = HitMap::default();
    form.draw_with_hits(
        area,
        &mut buf,
        &Theme::default(),
        UiLang::En,
        &super::super::preview::View::Empty,
        false,
        &mut hits,
    );
    let text: String = buf.content.iter().map(|c| c.symbol()).collect();
    assert!(
        text.contains("Supply a description or cover image"),
        "{text}"
    );
    assert!(!text.contains("Enter:"));
    assert!(!area.positions().any(|p|matches!(hits.hit(p.x,p.y),Some(HitTarget::RepoForm{index,..}) if index==form.fields.len())));
}

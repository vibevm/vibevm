use super::*;

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

#[test]
fn printable_input_and_required_validation() {
    let mut form = Form::new(ActionKind::CreateSpot, ActionTarget::default(), UiLang::En);
    assert!(matches!(
        form.handle(key(KeyCode::Enter), UiLang::En),
        FormEvent::Keep
    ));
    assert!(form.text_edit.is_some());
    assert!(form.error.is_none());
    for c in "qc12/ad".chars() {
        assert!(matches!(
            form.handle(key(KeyCode::Char(c)), UiLang::En),
            FormEvent::Keep
        ));
    }
    assert_eq!(form.fields[0].value(), "qc12/ad");
    form.handle(key(KeyCode::Down), UiLang::En);
    form.handle(key(KeyCode::Char('T')), UiLang::En);
    form.handle(key(KeyCode::Down), UiLang::En);
    form.handle(key(KeyCode::Right), UiLang::En);
    assert_eq!(form.fields[2].value(), "plain");
    form.focus = form.fields.len();
    assert!(matches!(
        form.handle(key(KeyCode::Enter), UiLang::En),
        FormEvent::Submit(PendingAction::CreateSpot(_))
    ));
}

#[test]
fn publish_confirmation_preserves_flags_and_image_hook() {
    let mut f = Form::new(ActionKind::Publish, ActionTarget::default(), UiLang::Ru);
    let toggle = |form: &mut Form, id: &str| {
        form.focus = form.fields.iter().position(|v| v.id == id).unwrap();
        form.handle(key(KeyCode::Right), UiLang::Ru);
    };
    toggle(&mut f, "delete_old");
    assert!(matches!(f.submit(UiLang::Ru), FormEvent::Keep));
    toggle(&mut f, "replace");
    let FormEvent::Submit(PendingAction::Publish(v)) = f.submit(UiLang::Ru) else {
        panic!("expected publication")
    };
    assert_eq!(v.values["replace"], "true");
    assert_eq!(v.values["delete_old"], "true");
    assert_eq!(v.values["package_dir"], ".");
    assert_eq!(f.image_preview_path(), None);
}
#[test]
fn install_project_choice_depends_on_project() {
    let mut target = ActionTarget::default();
    let form = Form::new(ActionKind::Install, target.clone(), UiLang::En);
    assert!(
        matches!(&form.fields[0].kind, FieldKind::Choice { options, .. } if options.len() == 1)
    );
    target.has_project = true;
    let form = Form::new(ActionKind::Install, target, UiLang::Ru);
    assert!(
        matches!(&form.fields[0].kind, FieldKind::Choice { options, .. } if options.len() == 2)
    );
}

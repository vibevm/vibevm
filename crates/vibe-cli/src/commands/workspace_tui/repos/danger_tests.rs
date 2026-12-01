use super::*;

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}
fn target() -> ActionTarget {
    ActionTarget {
        repo: "catalog".into(),
        channel: "public-channel".into(),
        coordinate: Some("group/pkg@1.2.3".into()),
        peer_id: Some("peer_42".into()),
        scope: "global".into(),
        is_spot: true,
        ..Default::default()
    }
}
#[test]
fn every_destructive_form_defaults_no_and_captures_shortcuts() {
    for lang in [UiLang::En, UiLang::Ru] {
        for kind in [
            ActionKind::Forget,
            ActionKind::DeleteRemote,
            ActionKind::RemoveVersion,
            ActionKind::DeleteMessages,
        ] {
            let mut f = Form::new(kind, target(), lang);
            assert!(f.fields.is_empty());
            assert!(!f.danger.as_ref().unwrap().confirmed_selected);
            for code in [KeyCode::Char('q'), KeyCode::Char('1'), KeyCode::F(2)] {
                assert!(matches!(f.handle(key(code), lang), FormEvent::Keep));
            }
            assert!(matches!(
                f.handle(key(KeyCode::Enter), lang),
                FormEvent::Cancel
            ));
            let mut f = Form::new(kind, target(), lang);
            f.handle(key(KeyCode::Right), lang);
            let FormEvent::Submit(action) = f.handle(key(KeyCode::Enter), lang) else {
                panic!("expected explicit approval");
            };
            let (_, values) = action.parts();
            assert_eq!(values.values["confirm"], "true");
            assert_eq!(values.target.repo, "catalog");
            if kind == ActionKind::DeleteRemote {
                assert_eq!(values.values["confirm_peer"], "peer_42");
            }
        }
    }
}
#[test]
fn cold_cache_remote_delete_retains_declaration_without_peer_typing() {
    let mut t = target();
    t.peer_id = None;
    t.registry_identity = Some("declaration".into());
    assert!(ActionKind::DeleteRemote.available(&t));
    let mut f = Form::new(ActionKind::DeleteRemote, t, UiLang::En);
    f.handle(key(KeyCode::Tab), UiLang::En);
    let FormEvent::Submit(action) = f.handle(key(KeyCode::Enter), UiLang::En) else {
        panic!("approval");
    };
    let (_, values) = action.parts();
    assert!(!values.values.contains_key("confirm_peer"));
    assert_eq!(
        values.target.registry_identity.as_deref(),
        Some("declaration")
    );
}
#[test]
fn gc_is_inspection_only_and_benign_actions_have_no_danger() {
    let mut f = Form::new(ActionKind::Gc, target(), UiLang::En);
    assert!(f.danger.is_none());
    f.focus = f.fields.len();
    let FormEvent::Submit(action) = f.handle(key(KeyCode::Enter), UiLang::En) else {
        panic!("inspection");
    };
    assert_eq!(action.parts().1.values["dry_run"], "true");
    assert!(!action.parts().1.values.contains_key("confirm"));
    for kind in [
        ActionKind::InfoAndLink,
        ActionKind::Toggle,
        ActionKind::Install,
        ActionKind::Recover,
        ActionKind::Sync,
        ActionKind::EditSettings,
    ] {
        assert!(Form::new(kind, target(), UiLang::En).danger.is_none());
    }
}
#[test]
fn danger_summary_is_localized_and_redacts_unsafe_channel() {
    for (lang, banner, scope) in [
        (UiLang::En, "DANGER ZONE", "Local configuration"),
        (
            UiLang::Ru,
            "ЗОНА ПОВЫШЕННОЙ ОПАСНОСТИ",
            "локальная конфигурация",
        ),
    ] {
        let mut t = target();
        t.channel = "https://t.me/+PRIVATE_SENTINEL".into();
        let f = Form::new(ActionKind::Forget, t, lang);
        let area = Rect::new(0, 0, 100, 25);
        let mut buf = Buffer::empty(area);
        f.draw(
            area,
            &mut buf,
            &Theme::default(),
            lang,
            &super::super::preview::View::Empty,
            false,
        );
        let text: String = buf.content.iter().map(|c| c.symbol()).collect();
        assert!(text.contains(banner));
        assert!(text.contains(scope));
        assert!(text.contains("catalog"));
        assert!(!text.contains("PRIVATE_SENTINEL"));
    }
}

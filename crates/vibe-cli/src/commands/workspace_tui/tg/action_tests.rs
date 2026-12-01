use super::*;
fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}
fn target() -> Target {
    Target {
        account: Some("primary".into()),
        accounts: vec!["primary".into(), "backup".into(), "other".into()],
        is_default: true,
        ..Default::default()
    }
}
fn open_danger(overlay: &mut Overlay, kind: Kind, target: &Target, lang: UiLang) {
    overlay.open(kind, target);
    if matches!(kind, Kind::Remove | Kind::Revoke) {
        assert!(matches!(&overlay.state, State::Form(f) if f.text == "backup"));
        overlay.handle(key(KeyCode::Right), target, lang);
        assert!(matches!(&overlay.state, State::Form(f) if f.text == "other"));
        overlay.handle(key(KeyCode::Enter), target, lang);
    }
    assert!(matches!(&overlay.state, State::Danger(_, state) if !state.confirmed_selected));
}
#[test]
fn every_destructive_operation_requires_explicit_yes_in_both_languages() {
    for lang in [UiLang::En, UiLang::Ru] {
        for kind in [Kind::Remove, Kind::Revoke, Kind::Clear, Kind::StopAll] {
            let target = target();
            let mut overlay = Overlay::default();
            open_danger(&mut overlay, kind, &target, lang);
            for code in [
                KeyCode::Char('q'),
                KeyCode::Char('1'),
                KeyCode::F(2),
                KeyCode::Char('y'),
            ] {
                assert!(matches!(
                    overlay.handle(key(code), &target, lang),
                    Reply::Handled
                ));
                assert!(overlay.active());
            }
            assert!(matches!(
                overlay.handle(key(KeyCode::Enter), &target, lang),
                Reply::Handled
            ));
            assert!(!overlay.active());
            open_danger(&mut overlay, kind, &target, lang);
            overlay.handle(key(KeyCode::Right), &target, lang);
            let Reply::Submit(action) = overlay.handle(key(KeyCode::Enter), &target, lang) else {
                panic!("approval");
            };
            match (kind, action) {
                (
                    Kind::Remove,
                    PendingAction::Remove {
                        account,
                        replacement,
                        confirmed,
                    },
                )
                | (
                    Kind::Revoke,
                    PendingAction::Revoke {
                        account,
                        replacement,
                        confirmed,
                    },
                ) => {
                    assert_eq!(account, "primary");
                    assert_eq!(replacement, "other");
                    assert!(confirmed);
                }
                (Kind::Clear, PendingAction::Clear { confirmed })
                | (Kind::StopAll, PendingAction::StopAll { confirmed }) => assert!(confirmed),
                _ => panic!("wrong operation"),
            }
        }
    }
}
#[test]
fn stop_shortcut_all_path_is_guarded_but_single_stop_is_benign() {
    let target = target();
    let mut overlay = Overlay::default();
    overlay.handle(key(KeyCode::Char('K')), &target, UiLang::En);
    assert!(matches!(
        overlay.handle(key(KeyCode::Enter), &target, UiLang::En),
        Reply::Submit(PendingAction::Stop)
    ));
    overlay.handle(key(KeyCode::Char('K')), &target, UiLang::En);
    overlay.handle(key(KeyCode::Right), &target, UiLang::En);
    assert!(matches!(
        overlay.handle(key(KeyCode::Enter), &target, UiLang::En),
        Reply::Handled
    ));
    assert!(
        matches!(&overlay.state, State::Danger(PendingAction::StopAll { .. }, state) if !state.confirmed_selected)
    );
}
#[test]
fn benign_actions_never_show_danger_and_nondefault_needs_no_replacement() {
    let mut target = target();
    let mut overlay = Overlay::default();
    for kind in [
        Kind::Login,
        Kind::Default,
        Kind::Status,
        Kind::Rename,
        Kind::Start,
        Kind::Social,
    ] {
        overlay.open(kind, &target);
        assert!(matches!(overlay.state, State::Form(_)));
    }
    target.is_default = false;
    overlay.open(Kind::Remove, &target);
    assert!(matches!(&overlay.state, State::Form(f) if f.text.is_empty()));
}
#[test]
fn danger_draw_has_safe_target_scope_and_localized_banner() {
    for (lang, banner) in [
        (UiLang::En, "DANGER ZONE"),
        (UiLang::Ru, "ЗОНА ПОВЫШЕННОЙ ОПАСНОСТИ"),
    ] {
        let target = target();
        for kind in [Kind::Remove, Kind::Revoke, Kind::Clear, Kind::StopAll] {
            let mut overlay = Overlay::default();
            open_danger(&mut overlay, kind, &target, lang);
            let area = Rect::new(0, 0, 100, 26);
            let mut buf = Buffer::empty(area);
            overlay.draw(area, &mut buf, &Theme::default(), lang);
            let text: String = buf.content.iter().map(|c| c.symbol()).collect();
            assert!(text.contains(banner));
            if matches!(kind, Kind::Remove | Kind::Revoke) {
                assert!(text.contains("primary"));
                assert!(text.contains("other"));
            }
        }
    }
}

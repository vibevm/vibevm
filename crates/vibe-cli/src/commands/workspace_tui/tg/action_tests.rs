#![deny(unsafe_code)]
use super::*;
fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(
        code,
        ratatui_crossterm::crossterm::event::KeyModifiers::NONE,
    )
}
fn target(context: Context) -> Target {
    Target {
        context,
        account: Some("primary".into()),
        accounts: vec!["primary".into(), "backup".into(), "other".into()],
        account_ids: vec![
            ("primary".into(), "immutable-primary".into()),
            ("backup".into(), "immutable-backup".into()),
        ],
        is_default: true,
        repo: Some("demo".into()),
        unbound_repos: vec!["broken-one".into(), "broken-two".into()],
        repo_enabled: true,
    }
}
fn type_text(overlay: &mut Overlay, target: &Target, text: &str) {
    for c in text.chars() {
        overlay.handle(key(KeyCode::Char(c)), target, UiLang::En);
    }
}
fn open_danger(overlay: &mut Overlay, kind: Kind, target: &Target) {
    overlay.open(kind, target);
    if matches!(kind, Kind::Remove | Kind::Revoke) {
        assert!(matches!(&overlay.state, State::Picker(_)));
        overlay.handle(key(KeyCode::Down), target, UiLang::En);
        overlay.handle(key(KeyCode::Enter), target, UiLang::En);
    }
    assert!(
        matches!(&overlay.state, State::Danger(_, state) if !state.keyboard.confirmed_selected)
    );
}
#[test]
fn every_destructive_operation_requires_explicit_yes_in_both_languages() {
    for lang in [UiLang::En, UiLang::Ru] {
        for kind in [Kind::Remove, Kind::Revoke, Kind::Clear, Kind::StopAll] {
            let target = target(Context::Account);
            let mut overlay = Overlay::default();
            open_danger(&mut overlay, kind, &target);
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
            open_danger(&mut overlay, kind, &target);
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
fn stop_all_guard_and_nondefault_removal_skip_picker() {
    let target = target(Context::Provider);
    let mut overlay = Overlay::default();
    overlay.handle(key(KeyCode::Char('K')), &target, UiLang::En);
    assert!(matches!(
        overlay.handle(key(KeyCode::Enter), &target, UiLang::En),
        Reply::Submit(PendingAction::Stop)
    ));
    overlay.handle(key(KeyCode::Char('X')), &target, UiLang::En);
    assert!(
        matches!(&overlay.state, State::Danger(PendingAction::StopAll { .. }, state) if !state.keyboard.confirmed_selected)
    );
    let mut target = target;
    target.is_default = false;
    overlay.open(Kind::Remove, &target);
    assert!(
        matches!(&overlay.state, State::Danger(PendingAction::Remove { replacement, .. }, state) if replacement.is_empty() && !state.keyboard.confirmed_selected)
    );
}
#[test]
fn menus_and_shortcuts_are_strictly_context_filtered() {
    for context in [
        Context::Provider,
        Context::Account,
        Context::Repo,
        Context::Unbound,
    ] {
        let t = target(context);
        let mut overlay = Overlay::default();
        overlay.handle(key(KeyCode::F(2)), &t, UiLang::En);
        assert!(matches!(&overlay.state, State::Menu(_, saved) if saved.context == context));
        for kind in kinds(&t) {
            assert!(match context {
                Context::Provider => !matches!(
                    kind,
                    Kind::Remove | Kind::Revoke | Kind::Create | Kind::Rebind
                ),
                Context::Account => matches!(
                    kind,
                    Kind::Default
                        | Kind::Status
                        | Kind::Rename
                        | Kind::Create
                        | Kind::Remove
                        | Kind::Revoke
                ),
                Context::Repo =>
                    matches!(kind, Kind::Share | Kind::Rebind | Kind::Toggle | Kind::Info),
                Context::Unbound => *kind == Kind::RebindAll,
            });
        }
        overlay.handle(key(KeyCode::Esc), &t, UiLang::En);
        let wrong = if context == Context::Provider {
            'd'
        } else {
            'l'
        };
        assert!(matches!(
            overlay.handle(key(KeyCode::Char(wrong)), &t, UiLang::En),
            Reply::Pass
        ));
    }
}
#[test]
fn pickers_rebind_one_and_all_without_typed_aliases() {
    for (context, shortcut) in [(Context::Repo, 'b'), (Context::Unbound, 'f')] {
        let t = target(context);
        let mut overlay = Overlay::default();
        overlay.handle(key(KeyCode::Char(shortcut)), &t, UiLang::En);
        type_text(&mut overlay, &t, "malicious-alias");
        let Reply::Submit(action) = overlay.handle(key(KeyCode::Enter), &t, UiLang::En) else {
            panic!("picker submit");
        };
        match action {
            PendingAction::Rebind { repo, account } => {
                assert_eq!(repo, "demo");
                assert_eq!(account, "default");
            }
            PendingAction::RebindAll { repos, account } => {
                assert_eq!(repos, t.unbound_repos);
                assert_eq!(account, "default");
            }
            _ => panic!("wrong picker"),
        }
    }
}
#[test]
fn create_share_toggle_info_and_sequential_check_actions() {
    for (context, code) in [
        (Context::Account, 'c'),
        (Context::Repo, 's'),
        (Context::Repo, 't'),
        (Context::Repo, 'i'),
        (Context::Provider, 'S'),
    ] {
        let t = target(context);
        let mut overlay = Overlay::default();
        let Reply::Submit(action) = overlay.handle(key(KeyCode::Char(code)), &t, UiLang::En) else {
            panic!("direct action");
        };
        assert!(match action {
            PendingAction::CreateSpot { account } => account == "primary",
            PendingAction::Share { repo } | PendingAction::Info { repo } => repo == "demo",
            PendingAction::Toggle { repo, enabled } => repo == "demo" && !enabled,
            PendingAction::CheckAll { accounts } => accounts == t.accounts,
            _ => false,
        });
    }
}
#[test]
fn login_captures_global_shortcuts_in_both_languages() {
    for lang in [UiLang::En, UiLang::Ru] {
        let mut overlay = Overlay::default();
        let target = Target::default();
        overlay.handle(key(KeyCode::Char('a')), &target, lang);
        overlay.handle(key(KeyCode::Enter), &target, lang);
        overlay.handle(key(KeyCode::Tab), &target, lang);
        type_text(&mut overlay, &target, "ql123");
        assert!(
            matches!(overlay.handle(key(KeyCode::Enter), &target, lang), Reply::Submit(PendingAction::Login { alias, .. }) if alias == "ql123")
        );
    }
}
#[test]
fn pin_picker_is_identity_bound_masked_and_requires_matching_confirmation() {
    for lang in [UiLang::En, UiLang::Ru] {
        let mut overlay = Overlay::default();
        let t = target(Context::Provider);
        overlay.handle(key(KeyCode::Char('P')), &t, lang);
        assert!(matches!(&overlay.state, State::Picker(_)));
        overlay.handle(key(KeyCode::Down), &t, lang);
        overlay.handle(key(KeyCode::Enter), &t, lang);
        overlay.handle(key(KeyCode::Tab), &t, lang);
        type_text(&mut overlay, &t, "old-secret");
        overlay.handle(key(KeyCode::Tab), &t, lang);
        type_text(&mut overlay, &t, "new-secret");
        overlay.handle(key(KeyCode::Enter), &t, lang);
        assert!(overlay.active());
        overlay.handle(key(KeyCode::Tab), &t, lang);
        type_text(&mut overlay, &t, "new-secret");
        let area = Rect::new(0, 0, 100, 26);
        let mut buf = Buffer::empty(area);
        overlay.draw(area, &mut buf, &Theme::default(), lang);
        let image: String = buf.content.iter().map(|c| c.symbol()).collect();
        assert!(
            !image.contains("old-secret")
                && !image.contains("new-secret")
                && !image.contains("immutable")
        );
        let Reply::Submit(action) = overlay.handle(key(KeyCode::Enter), &Target::default(), lang)
        else {
            panic!("PIN match");
        };
        assert!(!format!("{action:?}").contains("secret"));
        let PendingAction::SetPin {
            account,
            current,
            pin,
        } = action
        else {
            panic!("set PIN");
        };
        assert_eq!(account, "immutable-backup");
        assert_eq!(current.expose(), "old-secret");
        assert_eq!(pin.expose(), "new-secret");
        assert!(!overlay.active());
    }
}
#[test]
fn clear_pin_requires_account_picker_and_collects_current_pin() {
    let mut overlay = Overlay::default();
    let t = target(Context::Provider);
    overlay.open(Kind::Pin, &t);
    overlay.handle(key(KeyCode::Enter), &t, UiLang::En);
    overlay.handle(key(KeyCode::Right), &t, UiLang::En);
    overlay.handle(key(KeyCode::Tab), &t, UiLang::En);
    type_text(&mut overlay, &t, "current");
    assert!(
        matches!(overlay.handle(key(KeyCode::Enter), &t, UiLang::En), Reply::Submit(PendingAction::ClearPin { account, current }) if account == "immutable-primary" && current.expose() == "current")
    );
}
#[test]
fn social_converts_live_both_directions_and_discards_invites() {
    let mut overlay = Overlay::default();
    let t = Target::default();
    overlay.open(Kind::Social, &t);
    type_text(&mut overlay, &t, "https://t.me/publicrepo");
    let area = Rect::new(0, 0, 110, 30);
    let image = |overlay: &Overlay| {
        let mut buf = Buffer::empty(area);
        overlay.draw(area, &mut buf, &Theme::default(), UiLang::En);
        buf.content.iter().map(|c| c.symbol()).collect::<String>()
    };
    assert!(image(&overlay).contains("spot-telegram-publicrepo"));
    overlay.handle(key(KeyCode::Right), &t, UiLang::En);
    for _ in 0.."https://t.me/publicrepo".len() {
        overlay.handle(key(KeyCode::Backspace), &t, UiLang::En);
    }
    type_text(&mut overlay, &t, "spot-telegram-publicrepo");
    assert!(image(&overlay).contains("https://t.me/publicrepo"));
    overlay.open(Kind::Social, &t);
    type_text(&mut overlay, &t, "https://t.me/+INVITE_SENTINEL");
    let rendered = image(&overlay);
    assert!(!rendered.contains("INVITE_SENTINEL"));
    assert!(rendered.contains("discarded"));
    overlay.handle(key(KeyCode::Esc), &t, UiLang::En);
    assert!(!overlay.active());
}
#[test]
fn danger_draw_has_safe_target_scope_and_localized_banner() {
    for (lang, banner) in [
        (UiLang::En, "DANGER ZONE"),
        (UiLang::Ru, "ЗОНА ПОВЫШЕННОЙ ОПАСНОСТИ"),
    ] {
        let t = target(Context::Account);
        for kind in [Kind::Remove, Kind::Revoke, Kind::Clear, Kind::StopAll] {
            let mut overlay = Overlay::default();
            open_danger(&mut overlay, kind, &t);
            let area = Rect::new(0, 0, 100, 26);
            let mut buf = Buffer::empty(area);
            overlay.draw(area, &mut buf, &Theme::default(), lang);
            let text: String = buf.content.iter().map(|c| c.symbol()).collect();
            assert!(text.contains(banner));
        }
    }
}

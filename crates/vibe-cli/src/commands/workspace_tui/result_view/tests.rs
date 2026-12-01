use super::*;
use ratatui_crossterm::crossterm::event::KeyModifiers;
use serde_json::json;

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}
fn screen(view: &ResultView) -> String {
    let area = Rect::new(0, 0, 110, 30);
    let mut buf = Buffer::empty(area);
    view.render(area, &mut buf, &Theme::default());
    let mut text = String::new();
    for y in 0..area.height {
        for x in 0..area.width {
            text.push_str(buf[(x, y)].symbol());
        }
        text.push('\n');
    }
    text
}
fn preview() -> Value {
    json!({"repo":"test-repo","dry_run":true,"meta_generation":7,
        "orphans":[{"msg_id":42,"kind":"old_meta","filename":"password=DO_NOT_SHOW","size_bytes":1024},
            {"msg_id":43,"kind":"orphaned_package","filename":"session.bin","size_bytes":33}],
        "deleted_msg_ids":[], "plan_fingerprint":"a".repeat(64)})
}

#[test]
fn info_and_link_projects_real_fields_in_both_languages() {
    for (lang, title, enabled) in [
        (UiLang::En, "Repository info and link", "Enabled"),
        (UiLang::Ru, "Сведения и ссылка", "Включён"),
    ] {
        let view = ResultView::new(
            ResultKind::InfoAndLink,
            &[
                json!({"repo":"test-repo","mode":"raw","enabled":true,"channel":"Example channel",
                "account":"test-account","depth":20,"meta_generation":9,"package_count":3,"cache_bytes":1024}),
                json!({"repo":"test-repo","mode":"raw","public_url":"https://t.me/example",
                "share_command":"vibe token=DO_NOT_SHOW", "secret":"DO_NOT_SHOW"}),
            ],
            lang,
        );
        let text = screen(&view);
        for expected in [
            title,
            enabled,
            "spot:raw",
            "Example channel",
            "https://t.me/example",
        ] {
            assert!(text.contains(expected), "{expected}");
        }
        assert!(!text.contains("DO_NOT_SHOW"));
        assert!(
            view.rows
                .iter()
                .any(|(_, v)| v == "vibe registry spot add test-repo https://t.me/example --raw")
        );
    }
}

#[test]
fn all_done_cards_use_actual_contracts() {
    let cases = [
        (
            ResultKind::Publish,
            json!({"repo":"test-repo","pub_id":"id","group":"example", "name":"demo","version":"1.0.0","parts":2,"meta_msg_id":11,"meta_generation":4}),
        ),
        (
            ResultKind::Share,
            json!({"package":"example/demo@1.0.0","message_id":9,"share_url":"https://t.me/example/9"}),
        ),
        (
            ResultKind::ExportAccess,
            json!({"registry":"test-repo","exported":true,"share_url":"https://t.me/c/123/9"}),
        ),
        (
            ResultKind::CreateSpot,
            json!({"name":"test-repo","repo_id":"sensitive","peer_id":"sensitive", "peer_kind":"private_channel","exported_access_path":"/secret/access.zip"}),
        ),
        (
            ResultKind::Install,
            json!({"command":"install","ok":true,"complete":true,"project":"example", "materialised":["vibedeps/example/demo/1.0.0"],"skipped":[],"unchanged":false}),
        ),
    ];
    for lang in [UiLang::En, UiLang::Ru] {
        for (kind, payload) in &cases {
            let view = ResultView::new(*kind, std::slice::from_ref(payload), lang);
            assert!(!view.failed, "{kind:?}");
            assert!(!view.rows.is_empty());
            let text = screen(&view);
            assert!(!text.contains("sensitive"));
            assert!(!text.contains("/secret/"));
        }
    }
}

#[test]
fn tg_enum_projection_never_displays_unreachable_error_or_active_identity() {
    for lang in [UiLang::En, UiLang::Ru] {
        for live in [
            json!({"Active":{"session":"DO_NOT_SHOW"}}),
            json!({"Unreachable":"DO_NOT_SHOW"}),
            json!("Revoked"),
            json!("Offline"),
            Value::Null,
        ] {
            let view = ResultView::new(
                ResultKind::TgStatus,
                &[
                    json!({"account_id":"opaque","alias":"work","live_state":live,"protection":"file_only","write_pin_enabled":true}),
                    json!({"accounts":[{"account_id":"opaque","is_default":true,"session_present":true}]}),
                    json!({"running":true,"session":"DO_NOT_SHOW"}),
                ],
                lang,
            );
            assert!(!view.failed);
            assert!(!screen(&view).contains("DO_NOT_SHOW"));
            assert!(
                view.rows
                    .iter()
                    .any(|(label, _)| label == lang.tr("Default account", "Аккаунт по умолчанию"))
            );
        }
    }
}

#[test]
fn gc_danger_default_no_and_exact_single_use_approval() {
    for lang in [UiLang::En, UiLang::Ru] {
        let mut view = ResultView::new(ResultKind::Gc, &[preview()], lang);
        assert!(!screen(&view).contains("DO_NOT_SHOW"));
        assert_eq!(view.handle_key(key(KeyCode::Char('d'))), ResultEvent::Stay);
        assert!(!view.danger.as_ref().unwrap().confirmed_selected);
        assert!(screen(&view).contains(lang.tr("DANGER ZONE", "ЗОНА ПОВЫШЕННОЙ ОПАСНОСТИ")));
        assert_eq!(view.handle_key(key(KeyCode::Enter)), ResultEvent::Stay);
        assert!(view.danger.is_none());
        view.handle_key(key(KeyCode::Char('d')));
        view.handle_key(key(KeyCode::Right));
        let ResultEvent::PruneGc(approval) = view.handle_key(key(KeyCode::Enter)) else {
            panic!("expected approval");
        };
        assert_eq!(approval.repo, "test-repo");
        assert_eq!(approval.expected_plan, "a".repeat(64));
        assert_eq!(approval.meta_generation, 7);
        assert_eq!(approval.orphan_msg_ids, vec![42, 43]);
        view.handle_key(key(KeyCode::Char('d')));
        assert!(view.danger.is_none());
    }
}

#[test]
fn gc_rejects_missing_or_invalid_binding_and_prune_results() {
    for patch in [
        json!({"plan_fingerprint":null}),
        json!({"plan_fingerprint":"A".repeat(64)}),
        json!({"dry_run":false,"deleted_msg_ids":[42,43]}),
        json!({"deleted_msg_ids":[42]}),
        json!({"orphans":[]}),
        json!({"orphans":[{"msg_id":42,"kind":"unknown"}]}),
        json!({"orphans":[{"msg_id":42,"kind":"old_meta"},{"msg_id":42,"kind":"old_meta"}]}),
        json!({"ok":false}),
        json!({"error":"DO_NOT_SHOW"}),
    ] {
        let mut payload = preview();
        for (key, value) in patch.as_object().unwrap() {
            payload[key] = value.clone();
        }
        let mut view = ResultView::new(ResultKind::Gc, &[payload], UiLang::En);
        assert!(view.gc.is_none());
        view.handle_key(key(KeyCode::Char('d')));
        assert!(view.danger.is_none());
    }
}

#[test]
fn errors_and_untrusted_fields_fail_closed() {
    for lang in [UiLang::En, UiLang::Ru] {
        let view = ResultView::error("password: DO_NOT_SHOW\nBARE_OPAQUE_SESSION_BYTES", lang);
        let text = screen(&view);
        assert!(!text.contains("DO_NOT_SHOW"));
        assert!(!text.contains("BARE_OPAQUE_SESSION_BYTES"));
        assert!(text.contains(lang.tr("Operation failed", "Ошибка операции")));
        assert!(view.failed);
        let mut view = ResultView::new(
            ResultKind::InfoAndLink,
            &[
                json!({"repo":"token=DO_NOT_SHOW","account":"password: DO_NOT_SHOW", "channel":"https://t.me/+DO_NOT_SHOW","package_count":0,
                "share_command":"DO_NOT_SHOW","private_invite":"DO_NOT_SHOW"}),
            ],
            lang,
        );
        assert!(!screen(&view).contains("DO_NOT_SHOW"));
        assert_eq!(view.handle_key(key(KeyCode::Esc)), ResultEvent::Close);
    }
}

#[test]
fn links_commands_and_terminal_controls_are_allowlisted() {
    for raw in [
        "https://t.me/+DO_NOT_SHOW",
        "https://t.me/joinchat/DO_NOT_SHOW",
        "https://evil.test/example",
        "https://t.me/example?token=x",
        "https://t.me/example/9#secret",
        "https://t.me/example/9\u{1b}[2J",
        "https://t.me/c/123/0",
    ] {
        assert!(safety::public_url(raw).is_none());
    }
    for raw in [
        "https://t.me/example",
        "https://t.me/example/9",
        "https://t.me/c/123/9",
    ] {
        assert_eq!(safety::public_url(raw).as_deref(), Some(raw));
    }
    for raw in [
        "\u{1b}[2J",
        "hello\u{202e}world",
        "password DO_NOT_SHOW",
        "session=DO_NOT_SHOW",
        "PIN:1234",
    ] {
        assert_eq!(safety::safe_text(raw), "[redacted]");
    }
}

#[test]
fn tiny_and_scrolling_views_do_not_panic() {
    let mut view = ResultView::new(ResultKind::Gc, &[preview()], UiLang::Ru);
    for width in 0..15 {
        for height in 0..10 {
            let area = Rect::new(3, 5, width, height);
            view.render(area, &mut Buffer::empty(area), &Theme::default());
        }
    }
    for _ in 0..100 {
        view.handle_key(key(KeyCode::Down));
    }
    assert!(view.scroll < view.rows.len());
    for _ in 0..100 {
        view.handle_key(key(KeyCode::Up));
    }
    assert_eq!(view.scroll, 0);
}

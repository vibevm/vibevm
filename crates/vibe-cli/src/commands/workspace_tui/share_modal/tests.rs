use super::*;

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}
fn image(modal: &ShareModal, lang: UiLang, width: u16, height: u16) -> String {
    let area = Rect::new(0, 0, width, height);
    let mut buf = Buffer::empty(area);
    modal.draw(area, &mut buf, &Theme::default(), lang);
    (0..height)
        .map(|y| (0..width).map(|x| buf[(x, y)].symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn torrent_share_pins_hash_redacts_uri_secrets_and_copies_exact_values() {
    let hash = "a".repeat(40);
    let magnet = format!(
        "magnet:?xt=urn:btih:{hash}&dn=SECRET_NAME&tr=https%3A%2F%2Fuser%3ASECRET_TOKEN%40tracker.example%2Fannounce"
    );
    let mut modal = ShareModal::torrent(&hash, &magnet);
    assert_eq!(modal.rows.len(), 3);
    assert_eq!(modal.rows[0].value, format!("magnet:?xt=urn:btih:{hash}"));
    assert_eq!(modal.rows[1].value, hash);
    assert_eq!(
        modal.rows[2].value,
        format!("vibe torrent seed --infohash {hash}")
    );
    modal.clipboard = ClipboardMode::Osc52;
    modal.handle_with(key(KeyCode::Char('2')), |value, mode| {
        assert_eq!(value, hash);
        assert_eq!(mode, ClipboardMode::Osc52);
        Ok(())
    });
    for lang in [UiLang::En, UiLang::Ru] {
        let text = image(&modal, lang, 110, 30);
        assert!(text.contains("InfoHash") && text.contains("magnet:?xt"));
        assert!(!text.contains("SECRET"));
    }
    let mismatch = ShareModal::torrent(&hash, &format!("magnet:?xt=urn:btih:{}", "b".repeat(40)));
    assert_eq!(
        mismatch.rows[0].value,
        format!("magnet:?xt=urn:btih:{hash}")
    );
    assert!(ShareModal::torrent("--evil", &magnet).rows.is_empty());
}

#[test]
fn public_repository_package_and_git_rows_are_real_social_coordinates() {
    let repo = ShareModal::repository("demo", Some("https://t.me/PublicRepo"));
    assert_eq!(repo.rows[0].value, "https://t.me/publicrepo");
    assert_eq!(repo.rows[1].value, "spot-telegram-publicrepo");
    assert_eq!(
        repo.rows[2].value,
        "vibe registry spot add demo https://t.me/publicrepo"
    );
    let package = ShareModal::package(
        "org.example/pkg@1.2.3",
        Some("https://t.me/publicrepo"),
        Some(42),
    );
    assert_eq!(package.rows[0].value, "https://t.me/publicrepo/42");
    assert_eq!(package.rows[1].value, "spot-telegram-publicrepo-42");
    assert_eq!(package.rows[2].value, "vibe install org.example/pkg@1.2.3");
    for id in [None, Some(0), Some(-1)] {
        let package = ShareModal::package("org/pkg@1.0.0", Some("https://t.me/publicrepo"), id);
        assert_eq!(package.rows.len(), 1);
        assert_eq!(package.rows[0].slot, 3);
    }
    let git = ShareModal::repository("demo", Some("https://github.com/example/public"));
    assert_eq!(git.rows[0].value, "https://github.com/example/public");
    assert_eq!(git.rows[1].value, git.rows[0].value);
    assert_eq!(
        git.rows[2].value,
        "vibe registry add demo https://github.com/example/public"
    );
}

#[test]
fn rejects_private_credentials_queries_controls_and_shell_injection() {
    for bad in [
        "https://t.me/+INVITE_SENTINEL",
        "https://t.me/joinchat/INVITE_SENTINEL",
        "https://t.me/c/123/45",
        "https://t.me/repo?token=SECRET",
        "https://t.me/repo#SECRET",
        "https://t.me/share",
        "https://t.me/repo/42",
        "https://user:SECRET@github.com/org/repo",
        "https://github.com/org/repo?token=SECRET",
        "https://github.com/org/repo/../SECRET",
        "https://internal.example/org/repo",
        "https://github.com/org/repo;evil",
        "https://t.me/ab\nSECRET",
    ] {
        assert!(public_source(bad).is_none(), "{bad}");
        let modal = ShareModal::repository("demo", Some(bad));
        assert!(modal.private);
        assert_eq!(modal.rows.len(), 1);
        for lang in [UiLang::En, UiLang::Ru] {
            let view = image(&modal, lang, 110, 30);
            assert!(!view.contains("SECRET") && !view.contains("INVITE_SENTINEL"));
        }
    }
    for alias in ["-evil", "demo;touch", "$(evil)", "abc\nnext", ""] {
        let modal = ShareModal::repository(alias, None);
        assert!(modal.rows.is_empty());
    }
    for coord in [
        "org/pkg@1.0;evil",
        "-org/pkg@1",
        "org/pkg@$(evil)",
        "org/pkg@1@2",
        "org/pkg",
    ] {
        assert!(ShareModal::package(coord, None, None).rows.is_empty());
    }
}

#[test]
fn copy_is_explicit_press_only_injected_and_localized() {
    for (lang, copied, unavailable) in [
        (UiLang::En, "Copied!", "Clipboard unavailable"),
        (UiLang::Ru, "Скопировано!", "Буфер обмена недоступен"),
    ] {
        let mut modal = ShareModal::repository("demo", Some("https://t.me/publicrepo"));
        modal.clipboard = ClipboardMode::Osc52;
        let mut repeat = key(KeyCode::Char('1'));
        repeat.kind = KeyEventKind::Repeat;
        modal.handle_with(repeat, |_, _| panic!("repeat copied"));
        modal.handle_with(key(KeyCode::Down), |_, _| panic!("navigation copied"));
        modal.handle_with(key(KeyCode::Char('2')), |text, mode| {
            assert_eq!(mode, ClipboardMode::Osc52);
            assert_eq!(text, "spot-telegram-publicrepo");
            Ok(())
        });
        assert!(image(&modal, lang, 110, 30).contains(copied));
        modal.handle_with(key(KeyCode::Enter), |_, _| Err(()));
        assert_eq!(modal.clipboard, ClipboardMode::Unavailable);
        assert!(image(&modal, lang, 110, 30).contains(unavailable));
        modal.handle_with(key(KeyCode::Char('1')), |_, _| panic!("unsupported copied"));
        assert!(modal.handle_with(key(KeyCode::Esc), |_, _| panic!("close copied")));
    }
}

#[test]
fn long_rows_wrap_and_scroll_without_truncating_data() {
    let source = format!("https://github.com/{}/{}", "a".repeat(60), "b".repeat(60));
    let mut modal = ShareModal::repository("demo", Some(&source));
    let mut combined = image(&modal, UiLang::En, 40, 12);
    for _ in 0..10 {
        modal.handle_with(key(KeyCode::PageDown), |_, _| panic!("scroll copied"));
        combined.push_str(&image(&modal, UiLang::En, 40, 12));
    }
    assert!(combined.contains("bbbbbbbbbb"));
    assert!(combined.contains("vibe registry add"));
    assert_eq!(modal.rows[0].value, source);
}

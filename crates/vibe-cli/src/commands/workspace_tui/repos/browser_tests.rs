use super::*;
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

fn fixture() -> ReposState {
    use data::RepoKind;
    let repo = |name: &str| RepoEntry {
        name: name.into(),
        kind: RepoKind::Local,
        enabled: true,
        channel_or_source: "https://t.me/+private".into(),
        account: None,
        account_id: None,
        depth: None,
        repo_id: None,
        peer_id: None,
        source_scope: "global".into(),
        registry: None,
        root: PathBuf::new(),
    };
    let package = PackageRow {
        group: "group".into(),
        name: "needle".into(),
        version: "1.0".into(),
        kind: "module".into(),
        description: "token=secret".into(),
        post_msg_id: None,
        content_sha256: None,
        repo: "second".into(),
    };
    ReposState::synthetic(
        vec![repo("first"), repo("second")],
        vec![("second".into(), vec![package])],
    )
}

fn snapshot(state: &mut ReposState, lang: UiLang, width: u16, height: u16) -> String {
    use ratatui_core::layout::Position;
    let area = Rect::new(0, 0, width, height);
    let mut buf = Buffer::empty(area);
    state.draw(area, &mut buf, &Theme::default(), lang);
    (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buf[Position::new(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn synthetic_filter_modal_and_redaction() {
    for lang in [UiLang::En, UiLang::Ru] {
        let mut state = fixture();
        let key = |code| KeyEvent::new(code, KeyModifiers::NONE);
        state.handle(key(KeyCode::Char('/')), lang);
        for c in "second".chars() {
            state.handle(key(KeyCode::Char(c)), lang);
        }
        state.handle(key(KeyCode::Enter), lang);
        assert_eq!(
            state.selected_repo().map(|r| r.name.as_str()),
            Some("second")
        );
        state.handle(key(KeyCode::Tab), lang);
        assert_eq!(
            state.selected_repo().map(|r| r.name.as_str()),
            Some("second")
        );
        state.handle(key(KeyCode::Char('/')), lang);
        for c in "needle".chars() {
            state.handle(key(KeyCode::Char(c)), lang);
        }
        state.handle(key(KeyCode::Enter), lang);
        assert_eq!(state.visible_packages().len(), 1);
        state.handle(key(KeyCode::Enter), lang);
        assert!(state.captures_keys());
        let text = snapshot(&mut state, lang, 100, 40);
        assert!(text.contains(lang.tr("Package profile", "Профиль пакета")));
        assert!(!text.contains("private"));
        assert!(!text.contains("secret"));
        state.handle(key(KeyCode::Esc), lang);
        assert!(!state.captures_keys());
        for (w, h) in [(0, 0), (1, 1), (10, 3), (40, 8)] {
            let _ = snapshot(&mut state, lang, w, h);
        }
    }
}

#[test]
fn action_menu_and_form_capture_keys_in_both_languages() {
    for lang in [UiLang::En, UiLang::Ru] {
        let mut state = fixture();
        let key = |code| KeyEvent::new(code, KeyModifiers::NONE);
        state.handle(key(KeyCode::F(2)), lang);
        assert!(state.captures_keys());
        for (w, h) in [(100, 30), (72, 24), (1, 1)] {
            let _ = snapshot(&mut state, lang, w, h);
        }
        state.handle(key(KeyCode::Char('c')), lang);
        assert!(state.form.is_some());
        for c in "qc12/a".chars() {
            assert!(!state.handle(key(KeyCode::Char(c)), lang));
            assert!(state.form.is_some());
        }
        for (w, h) in [(100, 30), (72, 24)] {
            let _ = snapshot(&mut state, lang, w, h);
        }
        assert!(state.take_action().is_none());
        state.handle(key(KeyCode::Esc), lang);
        assert!(state.captures_keys()); // Esc first cancels the field edit.
        state.handle(key(KeyCode::Esc), lang);
        assert!(!state.captures_keys());
    }
}

#[test]
fn secrets_are_not_rendered_as_labels() {
    for value in [
        "https://t.me/+private",
        "token=secret",
        "key=secret",
        "joinchat/secret",
    ] {
        assert_eq!(safe(value), "[redacted]");
    }
    assert_eq!(safe("public channel"), "public channel");
}

#[test]
fn search_captures_switch_keys_and_escape_closes_it_in_both_languages() {
    for lang in [UiLang::En, UiLang::Ru] {
        let mut state = ReposState::synthetic(Vec::new(), Vec::new());
        let key = |code| KeyEvent::new(code, KeyModifiers::NONE);
        assert!(!state.handle(key(KeyCode::Char('/')), lang));
        assert!(state.captures_keys());
        assert!(!state.handle(key(KeyCode::Char('1')), lang));
        assert_eq!(state.filter, "1");
        assert!(!state.handle(key(KeyCode::Esc), lang));
        assert!(!state.captures_keys());
        assert!(state.handle(key(KeyCode::Char('q')), lang));
    }
}

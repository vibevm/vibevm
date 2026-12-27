#![deny(unsafe_code)]
use super::super::{Row, TgState, TransportKind};
use super::*;
use ratatui_crossterm::crossterm::event::{KeyEvent, KeyModifiers};
#[test]
fn edit_nonstandard_endpoint_and_trust_only_that_port() {
    let dir = tempfile::tempdir().unwrap();
    let mut view = View {
        store: Some(Hosts::open(dir.path()).unwrap()),
        ..Default::default()
    };
    for c in "+ssh://user@other.test:2222".chars() {
        view.handle(KeyCode::Char(c));
    }
    view.handle(KeyCode::Enter);
    view.handle(KeyCode::Char('e'));
    view.handle(KeyCode::Backspace);
    view.handle(KeyCode::Char('3'));
    view.handle(KeyCode::Enter);
    let store = view.store.as_mut().unwrap();
    let name = "user@other.test:2223";
    assert_eq!(store.names().next(), Some(name));
    let attempt = store.begin(name).unwrap();
    let key = Key::parse(
        "ssh-ed25519",
        "AAAAC3NzaC1lZDI1NTE5AAAAIAABAgMEBQYHCAkKCwwNDg8QERITFBUWFxgZGhscHR4f",
    )
    .unwrap();
    let fp = store.finish(attempt, Ok(key)).unwrap().unwrap();
    store.trust(name, &fp).unwrap();
    let path = dir.path().join("known_hosts");
    assert!(
        std::fs::read_to_string(&path)
            .unwrap()
            .starts_with("[other.test]:2223 ssh-ed25519 ")
    );
    store.forget(name).unwrap();
    assert_eq!(std::fs::read_to_string(path).unwrap(), "");
}
#[test]
fn add_default_probe_cancel_trust_and_forget() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = TgState::default();
    state.hosts.store = Some(Hosts::open(dir.path()).unwrap());
    let hit = |s: &mut TgState, k| {
        s.handle(KeyEvent::new(k, KeyModifiers::NONE), UiLang::En);
    };
    hit(&mut state, KeyCode::End);
    assert_eq!(
        state.selected_node(),
        Some(Row::Provider(TransportKind::Hosts))
    );
    for c in "+example.invalid".chars() {
        hit(&mut state, KeyCode::Char(c))
    }
    hit(&mut state, KeyCode::Enter);
    hit(&mut state, KeyCode::Char('Д'));
    use crate::commands::tree::tui::theme::{PaletteName, Tier};
    let t = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let lines = |v: &View, l| {
        v.lines(l, &t, 100, 20)
            .into_iter()
            .map(|line| line.to_string())
            .collect::<Vec<_>>()
            .join("\n")
    };
    let ru = lines(&state.hosts, UiLang::Ru);
    assert!(ru.contains("отключён"));
    assert!(lines(&state.hosts, UiLang::En).contains("disconnected"));
    assert!(
        ru.contains("Д Запускать") && ru.contains("З Забыть"),
        "{ru}"
    );
    assert_eq!(
        Hosts::open(dir.path()).unwrap().default_host(),
        "example.invalid"
    );
    let path = dir.path().join("known_hosts");
    for action in [
        KeyCode::Enter,
        KeyCode::Esc,
        KeyCode::Char('3'),
        KeyCode::Char('1'),
    ] {
        let store = state.hosts.store.as_mut().unwrap();
        let a = store.begin("example.invalid").unwrap();
        assert!(lines(&state.hosts, UiLang::En).contains("connecting"));
        assert!(lines(&state.hosts, UiLang::Ru).contains("подключается"));
        let key = Key::parse(
            "ssh-ed25519",
            "AAAAC3NzaC1lZDI1NTE5AAAAIAABAgMEBQYHCAkKCwwNDg8QERITFBUWFxgZGhscHR4f",
        )
        .unwrap();
        let (tx, rx) = mpsc::channel();
        state.hosts.probe = Some(rx);
        tx.send((a, Ok(key))).unwrap();
        assert!(state.poll());
        assert!(state.hosts.prompt.is_some());
        assert!(state.captures_keys());
        assert!(!path.exists());
        assert!(
            lines(&state.hosts, UiLang::Ru)
                .contains("Enter — отмена · Tab — к кнопке · Esc — отмена")
        );
        assert!(
            lines(&state.hosts, UiLang::En)
                .contains("Enter — cancel · Tab — switch · Esc — cancel")
        );
        if matches!(action, KeyCode::Char('1') | KeyCode::Esc) {
            hit(&mut state, KeyCode::Tab);
            assert!(lines(&state.hosts, UiLang::Ru).contains("Enter — Доверять"));
        }
        hit(
            &mut state,
            if action == KeyCode::Char('1') {
                KeyCode::Enter
            } else {
                action
            },
        );
        assert!(!state.captures_keys());
    }
    assert!(
        std::fs::read_to_string(&path)
            .unwrap()
            .starts_with("example.invalid ssh-ed25519 ")
    );
    hit(&mut state, KeyCode::Char('з'));
    assert_eq!(std::fs::read_to_string(path).unwrap(), "");
}

#[test]
fn rendered_health_tracks_verified_and_blocked_hosts() {
    use crate::commands::tree::tui::theme::{PaletteName, Tier};
    let tmp = tempfile::tempdir().unwrap();
    let mut store = Hosts::open(tmp.path()).unwrap();
    store.edit("add", "example.test").unwrap();
    let mut view = View {
        store: Some(store),
        ..Default::default()
    };
    let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    for (blocked, en, ru) in [
        (false, "available", "доступен"),
        (true, "blocked", "заблокирован"),
    ] {
        let store = view.store.as_mut().unwrap();
        let a = store.begin("example.test").unwrap();
        assert_eq!(
            store.catalog.finish(&a, "build", "build", blocked).is_err(),
            blocked
        );
        for (lang, word) in [(UiLang::En, en), (UiLang::Ru, ru)] {
            assert!(
                view.lines(lang, &theme, 100, 20)
                    .iter()
                    .any(|l| l.to_string() == format!("< example.test >  {word}"))
            );
        }
    }
}

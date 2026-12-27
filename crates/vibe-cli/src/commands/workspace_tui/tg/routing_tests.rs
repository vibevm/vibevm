#![deny(unsafe_code)]
use super::*;
use ratatui_crossterm::crossterm::event::{KeyCode, KeyModifiers};

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}
fn fixture() -> TgState {
    let mut state = TgState::default();
    state.snapshot.accounts.push(data::Account {
        alias: "work".into(),
        display_name: "Alice".into(),
        repos: vec![data::Repo {
            name: "demo".into(),
            channel_label: "News channel".into(),
            enabled: true,
            ..Default::default()
        }],
        ..Default::default()
    });
    state.snapshot.accounts.push(data::Account {
        alias: "home".into(),
        ..Default::default()
    });
    state
}
#[test]
fn root_is_a_collapsible_provider_and_focus_cycles() {
    let mut state = fixture();
    assert_eq!(
        state.selected_node(),
        Some(NetworkNode::Provider(TransportKind::Telegram))
    );
    state.handle(key(KeyCode::Left), UiLang::En);
    assert_eq!(state.rows().len(), 3);
    state.handle(key(KeyCode::Char(' ')), UiLang::En);
    assert_eq!(state.rows().len(), 6);
    state.handle(key(KeyCode::Tab), UiLang::En);
    assert_eq!(state.focus, NetworkFocus::Details);
    state.handle(key(KeyCode::BackTab), UiLang::En);
    assert_eq!(state.focus, NetworkFocus::Tree);
}
#[test]
fn filter_matches_names_channels_and_expands_without_mutating_folds() {
    let mut state = fixture();
    state.collapsed.insert("work".into());
    state.provider_collapsed = true;
    state.filter = "news".into();
    assert_eq!(
        state.rows(),
        vec![
            NetworkNode::Provider(TransportKind::Telegram),
            NetworkNode::TelegramAccount(0),
            NetworkNode::SpotRepo(Some(0), 0),
            NetworkNode::Provider(TransportKind::Torrent),
            NetworkNode::Provider(TransportKind::Hosts)
        ]
    );
    state.filter = "ALICE".into();
    assert_eq!(state.rows().len(), 5);
    state.filter = "demo".into();
    assert_eq!(state.rows().len(), 5);
    state.reset_filter();
    assert!(state.provider_collapsed && state.collapsed.contains("work"));
    assert_eq!(state.rows().len(), 3);
}
#[test]
fn filter_captures_shortcuts_and_escape_does_not_quit() {
    let mut state = fixture();
    state.handle(key(KeyCode::Char('/')), UiLang::En);
    assert!(state.captures_keys());
    for c in "123qla?".chars() {
        assert!(matches!(
            state.handle(key(KeyCode::Char(c)), UiLang::En),
            Outcome::None
        ));
    }
    assert_eq!(state.filter, "123qla?");
    assert!(!state.overlay.active());
    state.handle(key(KeyCode::Esc), UiLang::En);
    assert!(!state.captures_keys());
    assert!(state.filter.is_empty());
}
#[test]
fn exact_jumps_unfold_root_and_clear_filter_without_approximation() {
    let mut state = fixture();
    state.provider_collapsed = true;
    state.collapsed.insert("work".into());
    state.filter = "no-match".into();
    state.filter_active = true;
    assert!(state.select_search_target(Some("work"), Some("demo")));
    assert_eq!(
        state.selected_node(),
        Some(NetworkNode::SpotRepo(Some(0), 0))
    );
    assert!(!state.filter_active && state.filter.is_empty());
    assert!(!state.select_search_target(Some("home"), Some("demo")));
    assert!(state.select_search_target(None, None));
    assert_eq!(
        state.selected_node(),
        Some(NetworkNode::Provider(TransportKind::Telegram))
    );
}
#[test]
fn health_keeps_inconclusive_distinct_from_missing_session() {
    let mut state = fixture();
    state.record_account_check("work", Some(true));
    assert_eq!(
        state.account_health("work").unwrap().verdict,
        health::HealthVerdict::Verified
    );
    state.record_account_check("work", None);
    assert_eq!(
        state.account_health("work").unwrap().verdict,
        health::HealthVerdict::Inconclusive
    );
    state.record_account_check("work", Some(false));
    assert_eq!(
        state.account_health("work").unwrap().verdict,
        health::HealthVerdict::NeedsLogin
    );
    state.record_activity(None, true);
    assert!(state.recent_activity(None).unwrap().succeeded);
}
#[test]
fn context_hints_do_not_advertise_unrelated_actions() {
    let mut state = fixture();
    assert!(state.context_help(UiLang::En).contains("check all"));
    state.selected = 1;
    assert!(state.context_help(UiLang::En).contains("create Spot"));
    assert!(!state.context_help(UiLang::En).contains("daemon"));
    state.selected = 2;
    assert!(state.context_help(UiLang::En).contains("rebind"));
    assert!(!state.context_help(UiLang::En).contains("rename"));
}
#[test]
fn left_on_repo_selects_its_exact_parent() {
    let mut state = fixture();
    state.selected = 2;
    state.handle(key(KeyCode::Left), UiLang::En);
    assert_eq!(state.selected_node(), Some(NetworkNode::TelegramAccount(0)));
}
#[test]
fn account_create_and_repo_commands_preserve_exact_targets() {
    for lang in [UiLang::En, UiLang::Ru] {
        let mut state = fixture();
        state.selected = 1;
        assert!(
            matches!(state.handle(key(KeyCode::Char('c')), lang), Outcome::CreateSpot(account) if account == "work")
        );
        state.selected = 2;
        assert!(
            matches!(state.handle(key(KeyCode::Enter), lang), Outcome::Jump(repo) if repo == "demo")
        );
        assert!(
            matches!(state.handle(key(KeyCode::Char('t')), lang), Outcome::RepoToggle(repo, false) if repo == "demo")
        );
        assert!(
            matches!(state.handle(key(KeyCode::Char('i')), lang), Outcome::RepoInfo(repo) if repo == "demo")
        );
    }
}
#[test]
fn readonly_projection_does_not_schedule_a_loader() {
    let mut state = fixture();
    state.handle(key(KeyCode::Char('/')), UiLang::En);
    state.handle(key(KeyCode::Char('a')), UiLang::En);
    let _ = state.rows();
    assert!(!state.loading && state.refreshed.is_none());
}
#[test]
fn disallowed_account_keys_on_provider_and_repo_do_nothing() {
    let mut state = fixture();
    state.handle(key(KeyCode::Char('x')), UiLang::En);
    assert!(!state.overlay.active());
    state.selected = 2;
    state.handle(key(KeyCode::Char('n')), UiLang::En);
    assert!(!state.overlay.active());
}

#[test]
fn telegram_f8_requires_confirmation_before_clearing_cache() {
    let mut state = fixture();
    assert!(matches!(
        state.handle(key(KeyCode::F(8)), UiLang::En),
        Outcome::None
    ));
    assert!(state.overlay.active());
    state.handle(key(KeyCode::Right), UiLang::En);
    assert!(matches!(
        state.handle(key(KeyCode::Enter), UiLang::En),
        Outcome::Action(actions::PendingAction::Clear { confirmed: true })
    ));
}

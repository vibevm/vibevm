#![deny(unsafe_code)]
use serde_json::{Value, json};
use vibe_agents::accounts::{
    claude_home::Reset,
    rotation::{Account, Card, Cut, Registry},
    settings::reset_decision,
};
fn rotate(provider: &str, settings: Value) -> Option<Card> {
    let accounts = ["a", "b", "c"]
        .into_iter()
        .map(|id| Account {
            id: id.into(),
            label: id.into(),
            runtime: "local".into(),
            paused: false,
            subscription: true,
            authenticated_ms: 1,
            signed_out_ms: None,
            cooldown_ms: 0,
            windows: vec![],
        })
        .collect();
    let mut reg = Registry::new(provider, accounts, "a").unwrap();
    reg.automatic = true;
    reg.configure(&settings, 2);
    let cut = Cut {
        source: "a".into(),
        observed_ms: 3,
        reset_ms: 100,
        verified_subscription: true,
    };
    let plan = reg.plan(&cut, 4)?;
    reg.commit(plan, 5)
}
#[test]
// effect-witness: SET-ACCOUNTS-ACTIVE-CLAUDE
fn claude() {
    assert!(rotate("claude", json!({"active_claude":"a"})).is_some());
    assert!(rotate("claude", json!({"active_claude":"c"})).is_none());
}
#[test]
// effect-witness: SET-ACCOUNTS-ACTIVE-CODEX
fn codex() {
    assert!(rotate("codex", json!({"active_codex":"a"})).is_some());
    assert!(rotate("codex", json!({"active_codex":"b"})).is_none());
}
#[test]
// effect-witness: SET-ACCOUNTS-AUTOMATIC-SWITCHING
fn automatic() {
    for auto in [false, true] {
        assert_eq!(
            rotate("claude", json!({"automatic_switching":auto})).is_some(),
            auto
        );
    }
}
#[test]
// effect-witness: SET-ACCOUNTS-PAUSED-ACCOUNTS
fn paused() {
    for (paused, to) in [("b", "c"), ("c", "b")] {
        assert_eq!(
            rotate("codex", json!({"paused_accounts":[paused]}))
                .unwrap()
                .to,
            to
        );
    }
}
#[test]
// effect-witness: SET-ACCOUNTS-PROVIDER-ORDER
fn order() {
    for first in ["b", "c"] {
        assert_eq!(
            rotate("codex", json!({"provider_order":[first]}))
                .unwrap()
                .to,
            first
        );
    }
}
#[test]
// effect-witness: SET-ACCOUNTS-MANAGED-DISPLAY-NAMES
fn names() {
    for name in ["Team", "Personal"] {
        assert!(
            rotate("claude", json!({"managed_display_names":{"b":name}}))
                .unwrap()
                .render(false, "10:00")
                .contains(name)
        );
    }
}
fn check_reset(provider: &str, key: &str) {
    for skip in [false, true] {
        let result = reset_decision(
            &json!({(key):skip}),
            &json!({"provider":provider}),
            1,
            false,
        );
        assert_eq!(matches!(result, Reset::Spend), skip);
        assert_eq!(matches!(result, Reset::Confirm(_)), !skip);
    }
}
#[test]
// effect-witness: SET-ACCOUNTS-SKIP-CLAUDE-RESET-CONFIRM
fn reset_claude() {
    check_reset("claude", "skip_claude_reset_confirm");
}
#[test]
// effect-witness: SET-ACCOUNTS-SKIP-CODEX-RESET-CONFIRM
fn reset_codex() {
    check_reset("codex", "skip_codex_reset_confirm");
}

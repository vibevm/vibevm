//! Account enrollment compatibility and authentication presentation metadata.
use vibe_registry::spot::{accounts::*, transport::*};
struct Prompt;
impl LoginPrompt for Prompt {
    fn prompt_phone(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(Some("+501".into()))
    }
    fn prompt_code(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(Some("111".into()))
    }
    fn prompt_2fa_password(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(None)
    }
}
#[test]
fn handles_are_portable_but_account_ids_are_distinct() {
    let home = tempfile::tempdir().unwrap();
    let t = MockTelegramServer::new();
    t.add_user("u", "+501", "Олег Чирухин", "111", None)
        .unwrap();
    t.with_state(|s| s.set_account_username("u", Some("@olegchir".into())))
        .unwrap()
        .unwrap();
    let m = AccountManager::for_transport(home.path(), &t);
    for (explicit, alias) in [
        (None, "olegchir"),
        (None, "olegchir-2"),
        (None, "olegchir-3"),
        (Some("work"), "work"),
    ] {
        let p = m.login_interactive(explicit, &mut Prompt, &t).unwrap();
        assert_eq!(p.alias, alias);
        assert_eq!(
            p.identity(),
            format!(
                "{alias} (Олег Чирухин, @olegchir, account={alias}, id={})",
                p.account_id
            )
        );
    }
    assert_eq!(
        m.resolve_account_for_op(Some("default")).unwrap().alias,
        "olegchir"
    );
}
#[test]
fn probe_and_delivery_metadata_are_backward_compatible() {
    MemoryOsKeyring::default().probe().unwrap();
    assert!(matches!(
        UnavailableOsKeyring.probe(),
        Err(SpotAccountError::KeyringUnavailable(_))
    ));
    assert!(!keyring_install_hint().is_empty());
    let legacy = r#"{"challenge_id":"fixture","requires_2fa":false}"#;
    let mut c: AuthChallenge = serde_json::from_str(legacy).unwrap();
    assert!(c.delivery_hint.is_none());
    c.delivery_hint = Some("SMS".into());
    let round: AuthChallenge = serde_json::from_slice(&serde_json::to_vec(&c).unwrap()).unwrap();
    assert_eq!(round.delivery_hint, c.delivery_hint);
}

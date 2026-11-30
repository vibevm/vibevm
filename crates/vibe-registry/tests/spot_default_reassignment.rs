//! Integration tests for `SPOT14-ACCOUNTS` / S07 (`PROP-088#TG-ACCOUNT`, `#TG-DEFAULT`).

use std::collections::VecDeque;

use tempfile::TempDir;
use vibe_core::manifest::RegistrySection;
use vibe_core::spot::{SpotEndpointDecl, SpotRegistryConfig};
use vibe_registry::spot::accounts::{
    AccountManager, DeleteDefaultOutcome, LiveSessionState, LoginPrompt, SpotAccountError,
};
use vibe_registry::spot::transport::{
    MockTelegramServer, PeerId, TelegramError, TelegramTransport,
};

struct ScriptedPrompt {
    phones: VecDeque<Option<String>>,
    codes: VecDeque<Option<String>>,
    passwords: VecDeque<Option<String>>,
}

impl ScriptedPrompt {
    fn one(phone: Option<&str>, code: Option<&str>, password: Option<&str>) -> Self {
        Self {
            phones: VecDeque::from([phone.map(str::to_string)]),
            codes: VecDeque::from([code.map(str::to_string)]),
            passwords: VecDeque::from([password.map(str::to_string)]),
        }
    }
}

impl LoginPrompt for ScriptedPrompt {
    fn prompt_phone(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(self.phones.pop_front().flatten())
    }
    fn prompt_code(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(self.codes.pop_front().flatten())
    }
    fn prompt_2fa_password(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(self.passwords.pop_front().flatten())
    }
}

fn spot_registry_with_account(name: &str, account: Option<&str>) -> RegistrySection {
    RegistrySection::new_spot(
        name,
        SpotRegistryConfig {
            carrier: None,
            registry: SpotEndpointDecl {
                r#type: None,
                url: Some("https://t.me/example_spot".into()),
            },
            data: None,
            depth: None,
            account: account.map(str::to_string),
            repo_id: Some("repo-1".into()),
            key_ref: Some("spotkey_1".into()),
        },
    )
}

#[test]
fn spot_default_reassignment() {
    let settings = TempDir::new().unwrap();
    let mgr = AccountManager::from_settings_dir(settings.path()).with_keyring(std::sync::Arc::new(
        vibe_registry::spot::accounts::FileMockOsKeyring::new(
            settings.path().join("test-keyring.json"),
        ),
    ));
    let server = MockTelegramServer::new();

    server
        .add_user(
            "u_alice",
            "+1000001",
            "Alice",
            "11111",
            Some("pw-alice".into()),
        )
        .unwrap();
    server
        .add_user("u_bob", "+1000002", "Bob", "22222", None)
        .unwrap();
    server
        .add_user("u_carol", "+1000003", "Carol", "33333", None)
        .unwrap();

    // 0 accounts: no anonymous access, omitted & explicit "default" require login.
    assert!(matches!(
        mgr.resolve_account_for_op(None),
        Err(SpotAccountError::LoginRequired { .. })
    ));
    assert!(matches!(
        mgr.resolve_account_for_op(Some("default")),
        Err(SpotAccountError::LoginRequired { .. })
    ));
    assert!(matches!(
        mgr.ensure_account_or_login(
            None,
            false,
            &mut ScriptedPrompt::one(None, None, None),
            &server
        ),
        Err(SpotAccountError::LoginRequired { .. })
    ));

    // Failed logins (bad code, bad 2FA, cancel) leave ZERO local accounts or sessions.
    assert!(matches!(
        mgr.login_interactive(
            None,
            &mut ScriptedPrompt::one(Some("+1000001"), Some("wrong"), Some("pw-alice")),
            &server
        ),
        Err(SpotAccountError::Transport(TelegramError::InvalidCode))
    ));
    assert!(matches!(
        mgr.login_interactive(
            None,
            &mut ScriptedPrompt::one(Some("+1000001"), Some("11111"), Some("wrong-pw")),
            &server
        ),
        Err(SpotAccountError::Transport(TelegramError::InvalidPassword))
    ));
    assert!(matches!(
        mgr.login_interactive(
            None,
            &mut ScriptedPrompt::one(Some("+1000001"), None, None),
            &server
        ),
        Err(SpotAccountError::Cancelled)
    ));
    assert!(mgr.list_accounts().unwrap().is_empty());

    // First successful login (with 2FA) automatically becomes `default`.
    let alice = mgr
        .login_interactive(
            None,
            &mut ScriptedPrompt::one(Some("+1000001"), Some("11111"), Some("pw-alice")),
            &server,
        )
        .unwrap();
    assert_eq!(alice.alias, "default");
    assert_eq!(alice.user_id, "u_alice");
    let alice_session_path = mgr.layout().session_path(&alice.account_id).unwrap();
    assert!(alice_session_path.is_file());
    let peer_1 = PeerId("peer_1".into());
    let alice_cache_file = mgr
        .layout()
        .write_peer_cache_file(&alice.account_id, &peer_1, "cursor.json", b"{\"v\":1}")
        .unwrap();
    assert!(alice_cache_file.is_file());

    // Add second account `bob` and third account `carol`.
    let bob = mgr
        .login_interactive(
            Some("bob"),
            &mut ScriptedPrompt::one(Some("+1000002"), Some("22222"), None),
            &server,
        )
        .unwrap();
    let carol = mgr
        .login_interactive(
            Some("carol"),
            &mut ScriptedPrompt::one(Some("+1000003"), Some("33333"), None),
            &server,
        )
        .unwrap();
    assert_eq!(bob.alias, "bob");
    assert_eq!(carol.alias, "carol");

    // In-flight operation pins Alice BEFORE default reassignment.
    let in_flight = mgr.resolve_account_for_op(None).unwrap();
    assert_eq!(in_flight.account_id, alice.account_id);

    // Atomically move default to `bob`: sessions and cache do NOT move!
    let new_def = mgr.set_default("bob").unwrap();
    assert_eq!(new_def.account_id, bob.account_id);
    assert!(
        alice_session_path.is_file(),
        "alice session path must stay stable"
    );
    assert!(
        alice_cache_file.is_file(),
        "alice cache path must stay stable"
    );

    // Omitted account and explicit "default" now follow `bob`, while explicit `carol`
    // and the in-flight `PinnedAccount` stay pinned to their respective accounts.
    assert_eq!(
        mgr.resolve_account_for_op(None).unwrap().account_id,
        bob.account_id
    );
    assert_eq!(
        mgr.resolve_account_for_op(Some("default"))
            .unwrap()
            .account_id,
        bob.account_id
    );
    assert_eq!(
        mgr.resolve_account_for_op(Some("carol"))
            .unwrap()
            .account_id,
        carol.account_id
    );
    assert_eq!(in_flight.account_id, alice.account_id);
    assert_eq!(
        server.check_session(&in_flight.session).unwrap().user_id,
        "u_alice"
    );

    // Explicit missing account is NEVER substituted by `default`.
    assert!(matches!(
        mgr.resolve_account_for_op(Some("ghost")),
        Err(SpotAccountError::AccountNotFound { ref alias }) if alias == "ghost"
    ));
    assert!(matches!(
        mgr.ensure_account_or_login(
            Some("ghost"),
            false,
            &mut ScriptedPrompt::one(None, None, None),
            &server,
        ),
        Err(SpotAccountError::LoginRequired { .. })
    ));

    // Rename reports affected explicit [[registry]] references without touching registry.toml.
    let registries = vec![
        spot_registry_with_account("implicit_repo", None),
        spot_registry_with_account("default_repo", Some("default")),
        spot_registry_with_account("carol_repo", Some("carol")),
    ];
    let rename = mgr
        .rename_account("carol", "carol_work", &registries)
        .unwrap();
    assert_eq!(rename.old_alias, "carol");
    assert_eq!(rename.new_alias, "carol_work");
    assert_eq!(rename.affected_registries, vec!["carol_repo".to_string()]);
    assert!(matches!(
        mgr.rename_account("carol_work", "default", &registries),
        Err(SpotAccountError::ReservedDefaultAlias)
    ));

    // Offline logout_revoke refuses without claiming server revocation.
    assert!(matches!(
        mgr.logout_revoke("bob", Some("carol_work"), &registries, true, &server),
        Err(SpotAccountError::CannotRevokeOffline)
    ));
    let (_, offline_state) = mgr.check_live_status(Some("bob"), true, &server).unwrap();
    assert_eq!(offline_state, LiveSessionState::Offline);

    // Removing default with 2+ remaining accounts requires explicit selection.
    let err = mgr
        .forget_local("bob", None, &registries)
        .expect_err("must require new_default selection when 2+ remain");
    assert!(matches!(
        err,
        SpotAccountError::DefaultSelectionRequired { ref candidates } if candidates.len() == 2
    ));

    // Local forget of `bob` (picking `carol_work` as new default) does NOT revoke on server!
    let bob_session = bob.session.clone();
    let forget = mgr
        .forget_local("bob", Some("carol_work"), &registries)
        .unwrap();
    assert!(!forget.revoked_on_server);
    assert!(forget.local_removed);
    assert_eq!(
        forget.default_outcome,
        DeleteDefaultOutcome::ReassignedToChosen {
            account_id: carol.account_id.clone(),
            alias: "carol_work".into(),
        }
    );
    assert!(
        server.check_session(&bob_session).is_ok(),
        "local forget must NOT revoke session on Telegram server"
    );

    // Server logout of `carol_work` revokes on server AND auto-promotes sole remaining account (Alice).
    let carol_session = carol.session.clone();
    let logout = mgr
        .logout_revoke("carol_work", None, &registries, false, &server)
        .unwrap();
    assert!(logout.revoked_on_server);
    assert!(logout.local_removed);
    assert_eq!(
        logout.default_outcome,
        DeleteDefaultOutcome::PromotedToSoleRemaining {
            account_id: alice.account_id.clone(),
            alias: "account-1".into(),
        }
    );
    assert!(matches!(
        server.check_session(&carol_session),
        Err(TelegramError::SessionRevoked)
    ));
    assert_eq!(
        mgr.resolve_account_for_op(None).unwrap().account_id,
        alice.account_id
    );

    // Removing the final account leaves 0 accounts and triggers LoginRequired next time.
    let final_logout = mgr
        .logout_revoke("default", None, &registries, false, &server)
        .unwrap();
    assert!(final_logout.revoked_on_server);
    assert_eq!(
        final_logout.default_outcome,
        DeleteDefaultOutcome::NoAccountsRemaining
    );
    assert!(matches!(
        mgr.resolve_account_for_op(None),
        Err(SpotAccountError::LoginRequired { .. })
    ));

    // Interactive ensure_account_or_login logs in on demand and resumes.
    let resumed = mgr
        .ensure_account_or_login(
            None,
            true,
            &mut ScriptedPrompt::one(Some("+1000002"), Some("22222"), None),
            &server,
        )
        .unwrap();
    assert_eq!(resumed.user_id, "u_bob");
    assert_eq!(resumed.alias, "default");
}

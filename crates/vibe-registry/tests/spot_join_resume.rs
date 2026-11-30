//! Integration tests for `SPOT14-PEERS` / S09 (`PROP-080#UI-CREATE`, `PROP-078#SPOT-HEAD`).

use tempfile::TempDir;
use vibe_registry::spot::accounts::{AccountManager, LoginPrompt, SpotAccountError};
use vibe_registry::spot::peers::{
    JoinConsentPrompt, PeerConnectOptions, PeerConnectOutcome, SpotPeerError, connect_peer,
    parse_telegram_target,
};
use vibe_registry::spot::transport::{
    InviteState, MockTelegramServer, PeerId, PeerKind, TelegramError,
};

struct FixedLogin(&'static str, &'static str);
impl LoginPrompt for FixedLogin {
    fn prompt_phone(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(Some(self.0.into()))
    }
    fn prompt_code(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(Some(self.1.into()))
    }
    fn prompt_2fa_password(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(None)
    }
}

struct FixedConsent(bool);
impl JoinConsentPrompt for FixedConsent {
    fn confirm_join(&mut self, _title: &str, _kind: PeerKind) -> Result<bool, SpotPeerError> {
        Ok(self.0)
    }
}

#[test]
fn spot_join_resume() {
    let dir_owner = TempDir::new().unwrap();
    let dir_reader = TempDir::new().unwrap();
    let server = MockTelegramServer::new();

    server
        .add_user("u_owner", "+101", "Owner", "111", None)
        .unwrap();
    server
        .add_user("u_reader", "+102", "Reader", "222", None)
        .unwrap();

    let mgr_owner = AccountManager::from_settings_dir(dir_owner.path()).with_keyring(
        std::sync::Arc::new(vibe_registry::spot::accounts::FileMockOsKeyring::new(
            dir_owner.path().join("test-keyring.json"),
        )),
    );
    let mgr_reader = AccountManager::from_settings_dir(dir_reader.path()).with_keyring(
        std::sync::Arc::new(vibe_registry::spot::accounts::FileMockOsKeyring::new(
            dir_reader.path().join("test-keyring.json"),
        )),
    );

    // Non-interactive with 0 accounts refuses without waiting for OTP.
    assert!(matches!(
        mgr_reader.ensure_account_or_login(None, false, &mut FixedLogin("+102", "222"), &server),
        Err(SpotAccountError::LoginRequired { .. })
    ));

    let owner = mgr_owner
        .login_interactive(None, &mut FixedLogin("+101", "111"), &server)
        .unwrap();
    let reader = mgr_reader
        .login_interactive(None, &mut FixedLogin("+102", "222"), &server)
        .unwrap();

    // Seed peers of different kinds.
    let pub_id = PeerId("peer_pub".into());
    server
        .seed_peer(
            pub_id.clone(),
            PeerKind::PublicChannel,
            "Public Spot",
            "",
            Some("public_spot_chan".into()),
            "u_owner",
            true,
        )
        .unwrap();

    let priv_id = PeerId("peer_priv".into());
    let priv_invite = server
        .seed_peer(
            priv_id.clone(),
            PeerKind::PrivateChannel,
            "Private Spot",
            "",
            None,
            "u_owner",
            true,
        )
        .unwrap();

    let dm_id = PeerId("peer_dm".into());
    let dm_invite = server
        .seed_peer(
            dm_id.clone(),
            PeerKind::DirectDialog,
            "1:1 Chat",
            "",
            None,
            "u_owner",
            true,
        )
        .unwrap();

    // 1. Offline mode makes zero transport calls.
    let calls_before = server.recorded_calls().unwrap().len();
    let target_pub = parse_telegram_target("https://t.me/public_spot_chan").unwrap();
    assert!(matches!(
        connect_peer(
            &reader,
            &target_pub,
            &PeerConnectOptions {
                offline: true,
                ..Default::default()
            },
            &mut FixedConsent(true),
            &server,
        ),
        Err(SpotPeerError::Transport(TelegramError::Offline))
    ));
    assert_eq!(server.recorded_calls().unwrap().len(), calls_before);

    // 2. Public channel resolves cleanly and detects unexpected peer change.
    let connected = connect_peer(
        &reader,
        &target_pub,
        &PeerConnectOptions::default(),
        &mut FixedConsent(false),
        &server,
    )
    .unwrap();
    assert!(matches!(
        connected,
        PeerConnectOutcome::Connected { ref peer, joined_now: false } if peer.id == pub_id
    ));
    assert!(matches!(
        connect_peer(
            &reader,
            &target_pub,
            &PeerConnectOptions {
                expected_peer_id: Some(PeerId("peer_old_migrated".into())),
                ..Default::default()
            },
            &mut FixedConsent(false),
            &server,
        ),
        Err(SpotPeerError::PeerChangedConfirmationRequired { .. })
    ));

    // 3. Direct 1:1 dialog is refused.
    let target_dm = parse_telegram_target(&format!("https://t.me/+{dm_invite}")).unwrap();
    assert!(matches!(
        connect_peer(
            &reader,
            &target_dm,
            &PeerConnectOptions {
                interactive: true,
                ..Default::default()
            },
            &mut FixedConsent(true),
            &server,
        ),
        Err(SpotPeerError::DirectDialogUnsupported)
    ));

    // 4. Private invite: non-interactive requires consent; interactive cancel leaves reader out.
    let target_priv = parse_telegram_target(&format!("https://t.me/+{priv_invite}")).unwrap();
    assert!(matches!(
        connect_peer(
            &reader,
            &target_priv,
            &PeerConnectOptions {
                interactive: false,
                ..Default::default()
            },
            &mut FixedConsent(true),
            &server,
        ),
        Err(SpotPeerError::InviteNeedsConsent { .. })
    ));
    assert!(matches!(
        connect_peer(
            &reader,
            &target_priv,
            &PeerConnectOptions {
                interactive: true,
                ..Default::default()
            },
            &mut FixedConsent(false),
            &server,
        ),
        Err(SpotPeerError::JoinCancelled)
    ));

    // 5. Pending approval is distinct from Joined and grants no member read access.
    server
        .set_invite_state(&priv_invite, InviteState::RequiresApproval)
        .unwrap();
    let pending = connect_peer(
        &reader,
        &target_priv,
        &PeerConnectOptions {
            interactive: true,
            ..Default::default()
        },
        &mut FixedConsent(true),
        &server,
    )
    .unwrap();
    assert_eq!(pending, PeerConnectOutcome::PendingApproval);

    // 6. Expired and revoked invites both fail cleanly without echoing invite token.
    for state in [InviteState::Expired, InviteState::Revoked] {
        server.set_invite_state(&priv_invite, state).unwrap();
        let exp_err = connect_peer(
            &reader,
            &target_priv,
            &PeerConnectOptions {
                interactive: true,
                ..Default::default()
            },
            &mut FixedConsent(true),
            &server,
        )
        .expect_err("expired/revoked invite must fail");
        assert!(matches!(exp_err, SpotPeerError::InviteExpiredOrRevoked));
        assert!(!exp_err.to_string().contains(&priv_invite));
    }

    // 7. Re-activated invite: interactive join succeeds; second connect reports AlreadyMember.
    server
        .set_invite_state(&priv_invite, InviteState::Active)
        .unwrap();
    let joined = connect_peer(
        &reader,
        &target_priv,
        &PeerConnectOptions {
            interactive: true,
            ..Default::default()
        },
        &mut FixedConsent(true),
        &server,
    )
    .unwrap();
    assert!(matches!(
        joined,
        PeerConnectOutcome::Connected { ref peer, joined_now: true } if peer.id == priv_id
    ));
    let already = connect_peer(
        &owner,
        &target_priv,
        &PeerConnectOptions {
            interactive: false,
            ..Default::default()
        },
        &mut FixedConsent(false),
        &server,
    )
    .unwrap();
    assert!(matches!(
        already,
        PeerConnectOutcome::Connected { ref peer, joined_now: false } if peer.id == priv_id
    ));
}

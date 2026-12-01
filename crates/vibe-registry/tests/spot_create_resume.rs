//! Integration tests for `SPOT14-PUBLISH` / S15 (`PROP-088#UI-CREATE`, `PROP-086#SPOT-RIGHTS`).

use tempfile::TempDir;
use vibe_registry::spot::accounts::{AccountManager, LoginPrompt, SpotAccountError};
use vibe_registry::spot::peers::{
    JoinConsentPrompt, PeerConnectOptions, PeerConnectOutcome, connect_peer, parse_telegram_target,
    resolve_head,
};
use vibe_registry::spot::publish::{CreateRepoRequest, SpotPublishError, create_spot_repo};
use vibe_registry::spot::transport::{FaultKind, FaultRule, MockTelegramServer, PeerKind};
use vibe_registry::spot::wire::SpotKey;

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

struct AlwaysJoin;
impl JoinConsentPrompt for AlwaysJoin {
    fn confirm_join(
        &mut self,
        _title: &str,
        _kind: PeerKind,
    ) -> Result<bool, vibe_registry::spot::peers::SpotPeerError> {
        Ok(true)
    }
}

#[test]
fn spot_create_resume() {
    let dir_creator = TempDir::new().unwrap();
    let dir_reader = TempDir::new().unwrap();
    let export_dir = TempDir::new().unwrap();
    let server = MockTelegramServer::new();

    server
        .add_user("u_creator", "+601", "Creator", "111", None)
        .unwrap();
    server
        .add_user("u_reader", "+602", "Reader", "222", None)
        .unwrap();

    let mgr_creator = AccountManager::from_settings_dir(dir_creator.path()).with_keyring(
        std::sync::Arc::new(vibe_registry::spot::accounts::FileMockOsKeyring::new(
            dir_creator.path().join("test-keyring.json"),
        )),
    );
    let mgr_reader = AccountManager::from_settings_dir(dir_reader.path()).with_keyring(
        std::sync::Arc::new(vibe_registry::spot::accounts::FileMockOsKeyring::new(
            dir_reader.path().join("test-keyring.json"),
        )),
    );
    let creator = mgr_creator
        .login_interactive(None, &mut FixedLogin("+601", "111"), &server)
        .unwrap();
    let reader = mgr_reader
        .login_interactive(None, &mut FixedLogin("+602", "222"), &server)
        .unwrap();

    // Offline and DirectDialog are refused before any server write.
    let export_path = export_dir.path().join("new-repo.spot-access.json");
    assert!(matches!(
        create_spot_repo(
            &mgr_creator,
            &creator,
            &CreateRepoRequest {
                data_endpoint: None,
                alias: "new-spot".into(),
                kind: PeerKind::PrivateChannel,
                title: "My Spot Repo".into(),
                initial_about: "Company packages.".into(),
                repo_id: None,
                op_id: Some("op-offline".into()),
                export_access_to: Some(export_path.clone()),
            },
            true,
            &server,
        ),
        Err(SpotPublishError::OfflineWriteForbidden)
    ));
    assert!(matches!(
        create_spot_repo(
            &mgr_creator,
            &creator,
            &CreateRepoRequest {
                data_endpoint: None,
                alias: "dm-spot".into(),
                kind: PeerKind::DirectDialog,
                title: "DM".into(),
                initial_about: String::new(),
                repo_id: None,
                op_id: Some("op-dm".into()),
                export_access_to: None,
            },
            false,
            &server,
        ),
        Err(SpotPublishError::DirectDialogUnsupported)
    ));

    // Inject failure AFTER peer creation (on `edit_peer_about`)!
    server
        .push_fault(FaultRule {
            user_id: Some("u_creator".into()),
            op: "edit_peer_about".into(),
            kind: FaultKind::Disconnected,
        })
        .unwrap();

    let req = CreateRepoRequest {
        data_endpoint: None,
        alias: "team-spot".into(),
        kind: PeerKind::PrivateChannel,
        title: "Team Spot Channel".into(),
        initial_about: "Owner notes kept intact.".into(),
        repo_id: Some("team-spot-v1".into()),
        op_id: Some("op-create-42".into()),
        export_access_to: Some(export_path.clone()),
    };

    let err = create_spot_repo(&mgr_creator, &creator, &req, false, &server)
        .expect_err("first attempt must fail at edit_peer_about");
    let created_peer_id = match err {
        SpotPublishError::CreateFailedAfterPeer {
            peer_id,
            failed_step,
            ..
        } => {
            assert_eq!(failed_step, "edit_peer_about");
            peer_id
        }
        other => panic!("unexpected error: {other}"),
    };

    // Retry with the exact same `op_id`: MUST resume on `created_peer_id` without creating a 2nd chat!
    let report = create_spot_repo(&mgr_creator, &creator, &req, false, &server).unwrap();
    assert!(report.resumed_existing_peer);
    assert_eq!(report.peer.id, created_peer_id);
    assert!(report.peer.about.contains("Owner notes kept intact."));
    assert_eq!(
        report.exported_access_path.as_deref(),
        Some(export_path.as_path())
    );
    assert!(export_path.is_file());

    // Confirm `create_peer` was called strictly ONCE across both attempts!
    let create_calls = server
        .recorded_calls()
        .unwrap()
        .into_iter()
        .filter(|c| c.op == "create_peer")
        .count();
    assert_eq!(
        create_calls, 1,
        "retry must never create a second Telegram chat"
    );

    // Second independent account imports the exported access file, joins with consent,
    // and resolves the verified generation-0 empty META!
    let imported = mgr_reader
        .import_access_file(&export_path, "team-spot")
        .unwrap();
    let key_rec = mgr_reader.load_repo_key(&imported.key_ref).unwrap();
    let invite_url = key_rec.invite.as_ref().unwrap().0.clone();
    let target = parse_telegram_target(&invite_url).unwrap();
    let joined = connect_peer(
        &reader,
        &target,
        &PeerConnectOptions {
            expected_peer_id: None,
            interactive: true,
            offline: false,
        },
        &mut AlwaysJoin,
        &server,
    )
    .unwrap();
    let joined_peer = match joined {
        PeerConnectOutcome::Connected { peer, .. } => peer,
        other => panic!("expected connected peer, got {other:?}"),
    };
    assert_eq!(joined_peer.id, created_peer_id);

    let key = SpotKey::from_base64(&key_rec.key_b64.0).unwrap();
    let reader_head = resolve_head(
        &reader,
        &joined_peer.id,
        &imported.repo_id,
        &key,
        Some(mgr_reader.layout()),
        None,
        false,
        &server,
    )
    .unwrap();
    assert_eq!(reader_head.snapshot.generation, 0);
    assert!(reader_head.snapshot.entries.is_empty());
    assert_eq!(reader_head.doc_sha256, report.head_doc_sha256);
}

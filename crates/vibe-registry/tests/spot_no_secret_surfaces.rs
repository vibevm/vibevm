//! Privacy & offline surface audit (`SPOT14-ACCEPT-MOCK` / S21,
//! `PROP-086#SPOT-ACCESS`, `PROP-088#TG-CACHE`, `PROP-087#WIRE-WALK`).

use std::sync::Arc;

use tempfile::TempDir;
use vibe_registry::spot::accounts::{AccountManager, LoginPrompt, SpotAccountError};
use vibe_registry::spot::catalog::{
    SpotCatalogClient, SpotCatalogError, materialize_verified_package, scan_history_window,
};
use vibe_registry::spot::manager::{
    SpotManagerError, SpotRepoFormAction, SpotRepoManagerState, import_spot_repo,
};
use vibe_registry::spot::peers::{JoinConsentPrompt, resolve_head};
use vibe_registry::spot::publish::{
    CreateRepoRequest, PublishPackageRequest, SpotPublishError, create_spot_repo, publish_package,
};
use vibe_registry::spot::transport::{MockTelegramServer, PeerKind, PeerRights};
use vibe_registry::spot::wire::SpotKey;

const CANARY_PHONE: &str = "+19995550199";
const CANARY_CODE: &str = "CANARY_OTP_847291";
const CANARY_2FA: &str = "CANARY_2FA_PASS_XYZ987";

struct CanaryLogin;
impl LoginPrompt for CanaryLogin {
    fn prompt_phone(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(Some(CANARY_PHONE.into()))
    }
    fn prompt_code(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(Some(CANARY_CODE.into()))
    }
    fn prompt_2fa_password(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(Some(CANARY_2FA.into()))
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
fn spot_no_secret_surfaces() {
    let dir_a = TempDir::new().unwrap();
    let dir_b = TempDir::new().unwrap();
    let transfer = TempDir::new().unwrap();
    let install_dir = TempDir::new().unwrap();
    let pkg_dir = TempDir::new().unwrap();

    std::fs::write(
        pkg_dir.path().join("vibe.toml"),
        "[package]\ngroup = \"org.canary\"\nname = \"clean\"\nversion = \"1.0.0\"\nkind = \"flow\"\ndescription = \"secret audit\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(pkg_dir.path().join("vibevm/vibespecs")).unwrap();
    std::fs::write(pkg_dir.path().join("vibevm/vibespecs/doc.md"), "# Clean\n").unwrap();

    let server = Arc::new(MockTelegramServer::new());
    server
        .add_user(
            "u_canary_a",
            CANARY_PHONE,
            "CanaryAuthor",
            CANARY_CODE,
            Some(CANARY_2FA.into()),
        )
        .unwrap();
    server
        .add_user("u_canary_b", "+19995550200", "CanaryReader", "222222", None)
        .unwrap();

    let mgr_a = AccountManager::from_settings_dir(dir_a.path()).with_keyring(std::sync::Arc::new(
        vibe_registry::spot::accounts::FileMockOsKeyring::new(
            dir_a.path().join("test-keyring.json"),
        ),
    ));
    let mgr_b = AccountManager::from_settings_dir(dir_b.path()).with_keyring(std::sync::Arc::new(
        vibe_registry::spot::accounts::FileMockOsKeyring::new(
            dir_b.path().join("test-keyring.json"),
        ),
    ));
    let acct_a = mgr_a
        .login_interactive(None, &mut CanaryLogin, server.as_ref())
        .unwrap();

    let access_file = transfer.path().join("canary.spot-access.json");
    let created = create_spot_repo(
        &mgr_a,
        &acct_a,
        &CreateRepoRequest {
            data_endpoint: None,
            alias: "canary-repo".into(),
            kind: PeerKind::PrivateChannel,
            title: "Canary Private".into(),
            initial_about: "Clean bio.".into(),
            repo_id: Some("canary-repo-id".into()),
            op_id: Some("op-canary-create".into()),
            export_access_to: Some(access_file.clone()),
        },
        false,
        server.as_ref(),
    )
    .unwrap();
    let key_rec = mgr_a.load_repo_key(&created.key_ref).unwrap();
    let canary_key = key_rec.key_b64.0.clone();
    let canary_invite = key_rec.invite.as_ref().unwrap().0.clone();
    let key = SpotKey::from_base64(&canary_key).unwrap();

    let published = publish_package(
        &acct_a,
        mgr_a.layout(),
        &key,
        &PublishPackageRequest {
            torrent: None,
            filename: None,
            new_meta: false,
            zip: false,
            repo_id: created.repo_id.clone(),
            peer_id: created.peer.id.clone(),
            package_dir: pkg_dir.path().to_path_buf(),
            custom_cover_png: None,
            description: Some("v1".into()),
            max_chunk_plaintext: 1024 * 1024,
            op_id: Some("op-canary-pub".into()),
            replace: false,
            delete_old: false,
            presentation_only_update: false,
        },
        false,
        server.as_ref(),
    )
    .unwrap();

    // Import into Reader B and install.
    let reg_b = dir_b.path().join("registry.toml");
    struct ReaderLogin;
    impl LoginPrompt for ReaderLogin {
        fn prompt_phone(&mut self) -> Result<Option<String>, SpotAccountError> {
            Ok(Some("+19995550200".into()))
        }
        fn prompt_code(&mut self) -> Result<Option<String>, SpotAccountError> {
            Ok(Some("222222".into()))
        }
        fn prompt_2fa_password(&mut self) -> Result<Option<String>, SpotAccountError> {
            Ok(None)
        }
    }
    server
        .add_member_with_rights(&created.peer.id, "u_canary_b", PeerRights::reader_only())
        .unwrap();
    let summary_b = import_spot_repo(
        &mgr_b,
        &reg_b,
        "canary-repo",
        &access_file,
        None,
        true,
        &mut ReaderLogin,
        &mut AlwaysJoin,
        false,
        server.as_ref(),
    )
    .unwrap();
    let acct_b = mgr_b.resolve_account_for_op(None).unwrap();
    let reg_cfg_b = vibe_core::GlobalRegistryConfig::load_from(&reg_b).unwrap();
    let client_b = SpotCatalogClient::open(
        &reg_cfg_b.registries[0],
        dir_b.path(),
        server.clone(),
        false,
        Some(created.peer.id.clone()),
    )
    .unwrap();
    let fetched = client_b
        .fetch_package_default("org.canary", "clean", "1.0.0", None)
        .unwrap();
    materialize_verified_package(&fetched, install_dir.path()).unwrap();

    // Collect EVERY observable non-secret surface:
    // 1. registry.toml
    // 2. lock JSON
    // 3. AccountSummary JSON
    // 4. SpotRepoSummary JSON
    // 5. Debug formatting of PinnedAccount, StoredKeyRecord, SpotKey, PublishOutcome
    // 6. All persisted receipt files under cache/
    // 7. Recorded mock server call log
    let reg_b_toml = std::fs::read_to_string(&reg_b).unwrap();
    let lock_json = serde_json::to_string(&fetched.lock_record).unwrap();
    let acct_json = serde_json::to_string(&mgr_a.list_accounts().unwrap()).unwrap();
    let repo_json = serde_json::to_string(&summary_b).unwrap();
    let debug_surface = format!("{acct_a:?} {acct_b:?} {key_rec:?} {key:?} {published:?}");
    let calls_json = serde_json::to_string(&server.recorded_calls().unwrap()).unwrap();

    let mut receipts_blob = String::new();
    for entry in walkdir::WalkDir::new(mgr_a.layout().cache_root())
        .into_iter()
        .flatten()
    {
        if entry.file_type().is_file()
            && entry.path().extension().is_some_and(|ext| ext == "json")
            && let Ok(text) = std::fs::read_to_string(entry.path())
        {
            receipts_blob.push_str(&text);
        }
    }

    let canaries = [
        CANARY_PHONE,
        CANARY_CODE,
        CANARY_2FA,
        canary_key.as_str(),
        canary_invite.as_str(),
        acct_a.session.0.as_str(),
        acct_b.session.0.as_str(),
    ];
    let surfaces = [
        ("registry.toml", reg_b_toml.as_str()),
        ("lock_json", lock_json.as_str()),
        ("accounts_json", acct_json.as_str()),
        ("repo_summary_json", repo_json.as_str()),
        ("debug_surface", debug_surface.as_str()),
        ("recorded_calls", calls_json.as_str()),
        ("cache_receipts", receipts_blob.as_str()),
    ];
    for (surface_name, body) in surfaces {
        for canary in canaries {
            assert!(
                !body.contains(canary),
                "secret canary leaked into {surface_name}"
            );
        }
    }

    // Offline posture across ALL read/write paths makes ZERO Telegram calls or login attempts!
    let calls_before_offline = server.recorded_calls().unwrap().len();
    assert!(
        resolve_head(
            &acct_b,
            &created.peer.id,
            &created.repo_id,
            &key,
            Some(mgr_b.layout()),
            None,
            true,
            server.as_ref(),
        )
        .is_ok()
    );
    let client_b_off = SpotCatalogClient::open(
        &reg_cfg_b.registries[0],
        dir_b.path(),
        server.clone(),
        true,
        Some(created.peer.id.clone()),
    )
    .unwrap();
    assert!(
        client_b_off
            .fetch_package_default("org.canary", "clean", "1.0.0", Some(&fetched.lock_record))
            .is_ok()
    );
    assert!(matches!(
        publish_package(
            &acct_a,
            mgr_a.layout(),
            &key,
            &PublishPackageRequest {
                torrent: None,
                filename: None,
                new_meta: false,
                zip: false,
                repo_id: created.repo_id.clone(),
                peer_id: created.peer.id.clone(),
                package_dir: pkg_dir.path().to_path_buf(),
                custom_cover_png: None,
                description: None,
                max_chunk_plaintext: 1024 * 1024,
                op_id: None,
                replace: false,
                delete_old: false,
                presentation_only_update: false,
            },
            true,
            server.as_ref(),
        ),
        Err(SpotPublishError::OfflineWriteForbidden)
    ));
    let mut off_tui = SpotRepoManagerState::load(reg_b.clone(), true).unwrap();
    assert!(matches!(
        off_tui.apply_action(
            SpotRepoFormAction::DisableSpotPointer {
                peer_id: created.peer.id.clone(),
            },
            Some(&acct_b),
            Some(server.as_ref()),
        ),
        Err(SpotManagerError::OfflineWriteForbidden)
    ));
    assert!(matches!(
        scan_history_window(
            &acct_b,
            &created.peer.id,
            Some(20),
            10,
            true,
            None,
            Some(mgr_b.layout()),
            true,
            server.as_ref(),
        ),
        Err(SpotCatalogError::OfflineCacheMiss)
    ));
    assert_eq!(
        server.recorded_calls().unwrap().len(),
        calls_before_offline,
        "offline operations must trigger ZERO Telegram transport calls"
    );

    // Selective cache clear preserves sessions and keys and makes ZERO Telegram calls.
    let key_ref_b = summary_b.key_ref.unwrap();
    mgr_b
        .clear_history_cache_for_peer(None, &created.peer.id)
        .unwrap();
    assert!(mgr_b.resolve_account_for_op(None).is_ok());
    assert!(mgr_b.load_repo_key(&key_ref_b).is_ok());
    assert_eq!(server.recorded_calls().unwrap().len(), calls_before_offline);
}

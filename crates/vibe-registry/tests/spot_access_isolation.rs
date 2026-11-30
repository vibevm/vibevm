//! Integration tests for `SPOT14-ACCOUNTS` / S08 (`PROP-086#SPOT-ACCESS`, `PROP-088#TG-CACHE`).

use base64::{Engine as _, engine::general_purpose::STANDARD};
use tempfile::TempDir;
use vibe_core::GlobalRegistryConfig;
use vibe_core::spot::{SpotAccessFile, SpotEndpointDecl, SpotSecret, SpotTransportKind};
use vibe_registry::spot::accounts::{
    AccountManager, LoginPrompt, PLAINTEXT_CACHE_NOTICE, SpotAccountError, SpotStorageLayout,
};
use vibe_registry::spot::transport::{MockTelegramServer, PeerId};

struct OneShotPrompt {
    phone: &'static str,
    code: &'static str,
}

impl LoginPrompt for OneShotPrompt {
    fn prompt_phone(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(Some(self.phone.into()))
    }
    fn prompt_code(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(Some(self.code.into()))
    }
    fn prompt_2fa_password(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(None)
    }
}

#[test]
fn spot_access_isolation() {
    let dir_a = TempDir::new().unwrap();
    let dir_b = TempDir::new().unwrap();
    let transfer_dir = TempDir::new().unwrap();
    let server = MockTelegramServer::new();
    server
        .add_user("u_one", "+1999001", "UserOne", "77777", None)
        .unwrap();
    server
        .add_user("u_two", "+1999002", "UserTwo", "88888", None)
        .unwrap();

    let mgr_a = AccountManager::from_settings_dir(dir_a.path()).with_keyring(std::sync::Arc::new(
        vibe_registry::spot::accounts::FileMockOsKeyring::new(
            dir_a.path().join("test-keyring.json"),
        ),
    ));
    let mgr_b = AccountManager::with_layout(
        SpotStorageLayout::from_settings_dir(dir_b.path()).with_max_cache_bytes(256),
    )
    .with_keyring(std::sync::Arc::new(
        vibe_registry::spot::accounts::FileMockOsKeyring::new(
            dir_b.path().join("test-keyring.json"),
        ),
    ));

    let acct_a = mgr_a
        .login_interactive(
            None,
            &mut OneShotPrompt {
                phone: "+1999001",
                code: "77777",
            },
            &server,
        )
        .unwrap();
    let acct_b = mgr_b
        .login_interactive(
            None,
            &mut OneShotPrompt {
                phone: "+1999002",
                code: "88888",
            },
            &server,
        )
        .unwrap();

    // Synthetic canary key & private invite (never real credentials).
    let canary_key_bytes = [0x5Au8; 32];
    let canary_key_b64 = STANDARD.encode(canary_key_bytes);
    let canary_invite = "https://t.me/+CANARY_PRIVATE_INVITE_TOKEN_98765";

    let access = SpotAccessFile {
        schema: 1,
        protocol: "vibe-spot-access/1".into(),
        repo_id: "corp-spot-alpha".into(),
        registry: SpotEndpointDecl {
            r#type: Some(SpotTransportKind::Telegram),
            url: Some(canary_invite.into()),
        },
        key_b64: SpotSecret(canary_key_b64.clone()),
        name: Some("corp-spot".into()),
        data: None,
        invite: Some(SpotSecret(canary_invite.into())),
        depth: Some(25),
        required_features: vec![],
    };

    // Export to private 0o600 file.
    let export_path = transfer_dir.path().join("corp-spot.spot-access.json");
    mgr_a.export_access_file(&access, &export_path).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&export_path)
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600, "exported access file must be owner-only 0o600");
    }
    let exported_json = std::fs::read_to_string(&export_path).unwrap();
    assert!(!exported_json.contains(&acct_a.session.0));
    assert!(!exported_json.contains("+1999001"));
    assert!(!exported_json.contains("publishers"));

    // Invalid access file with forbidden session field is rejected BEFORE writing any key.
    let bad_path = transfer_dir.path().join("bad.json");
    std::fs::write(
        &bad_path,
        r#"{"schema":1,"protocol":"vibe-spot-access/1","repo_id":"x","registry":{"url":"https://t.me/x"},"key_b64":"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=","session":"LEAK"}"#,
    )
    .unwrap();
    assert!(matches!(
        mgr_b.import_access_file(&bad_path, "bad"),
        Err(SpotAccountError::InvalidAccessFile(_))
    ));
    assert!(
        !mgr_b.layout().keys_dir().exists()
            || std::fs::read_dir(mgr_b.layout().keys_dir())
                .unwrap()
                .next()
                .is_none(),
        "rejected access file must write zero key files"
    );

    // Import under second profile B.
    let imported = mgr_b.import_access_file(&export_path, "corp-spot").unwrap();
    assert_eq!(imported.repo_id, "corp-spot-alpha");
    assert_eq!(imported.locator_ref, "spot://telegram/corp-spot-alpha");
    let spot_cfg = imported.registry_entry.spot.as_ref().unwrap();
    assert_eq!(
        spot_cfg.registry.url.as_deref(),
        Some("spot://telegram/corp-spot-alpha")
    );
    assert_eq!(spot_cfg.key_ref.as_deref(), Some(imported.key_ref.as_str()));

    // Serialize registry.toml and check zero secret canary leaks in TOML, JSON, or Debug.
    let reg_cfg = GlobalRegistryConfig {
        registries: vec![imported.registry_entry.clone()],
        ..Default::default()
    };
    let reg_path = dir_b.path().join("registry.toml");
    reg_cfg.write_to(&reg_path).unwrap();
    let reg_toml = std::fs::read_to_string(&reg_path).unwrap();
    let debug_dump = format!(
        "{:?} {:?} {:?}",
        acct_b,
        mgr_b.load_repo_key(&imported.key_ref).unwrap(),
        access
    );
    for surface in [&reg_toml, &debug_dump] {
        assert!(
            !surface.contains(&canary_key_b64),
            "key leaked into surface"
        );
        assert!(
            !surface.contains(canary_invite),
            "invite leaked into surface"
        );
        assert!(
            !surface.contains(&acct_b.session.0),
            "session leaked into surface"
        );
        assert!(!surface.contains("+1999002"), "phone leaked into surface");
    }

    // Stored key is outside disposable cache and owner-only.
    let key_path = mgr_b.layout().key_path(&imported.key_ref).unwrap();
    assert!(key_path.starts_with(mgr_b.layout().private_dir()));
    assert!(!key_path.starts_with(mgr_b.layout().cache_root()));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&key_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    // Peer-isolated disposable history cache with size bound & selective clear.
    let peer_1 = PeerId("peer_alpha".into());
    let peer_2 = PeerId("peer_beta".into());
    mgr_b
        .layout()
        .write_peer_cache_file(&acct_b.account_id, &peer_1, "history.json", b"alpha-msg")
        .unwrap();
    mgr_b
        .layout()
        .write_peer_cache_file(&acct_b.account_id, &peer_2, "history.json", b"beta-msg")
        .unwrap();

    // Second peer cannot read first peer's cache.
    assert_eq!(
        mgr_b
            .layout()
            .read_peer_cache_file(&acct_b.account_id, &peer_1, "history.json")
            .unwrap()
            .as_deref(),
        Some(b"alpha-msg".as_slice())
    );
    assert_eq!(
        mgr_b
            .layout()
            .read_peer_cache_file(&acct_b.account_id, &peer_2, "history.json")
            .unwrap()
            .as_deref(),
        Some(b"beta-msg".as_slice())
    );

    // Cache size cap is enforced cleanly.
    let huge = vec![b'x'; 512];
    assert!(matches!(
        mgr_b
            .layout()
            .write_peer_cache_file(&acct_b.account_id, &peer_1, "overflow.json", &huge),
        Err(SpotAccountError::CacheLimitExceeded { .. })
    ));

    // Clearing peer_1 cache makes ZERO Telegram calls, preserves peer_2, sessions, and keys!
    let calls_before = server.recorded_calls().unwrap().len();
    let reclaimed = mgr_b.clear_history_cache_for_peer(None, &peer_1).unwrap();
    assert!(reclaimed > 0);
    assert_eq!(
        server.recorded_calls().unwrap().len(),
        calls_before,
        "clearing cache must never contact Telegram"
    );
    assert!(
        mgr_b
            .layout()
            .read_peer_cache_file(&acct_b.account_id, &peer_1, "history.json")
            .unwrap()
            .is_none()
    );
    assert!(
        mgr_b
            .layout()
            .read_peer_cache_file(&acct_b.account_id, &peer_2, "history.json")
            .unwrap()
            .is_some()
    );
    assert!(mgr_b.resolve_account_for_op(None).is_ok());
    assert_eq!(
        mgr_b.load_repo_key(&imported.key_ref).unwrap().key_b64.0,
        canary_key_b64
    );

    // Clearing all history cache still preserves sessions & keys.
    mgr_b.clear_all_history_cache().unwrap();
    assert!(mgr_b.resolve_account_for_op(None).is_ok());
    assert!(mgr_b.load_repo_key(&imported.key_ref).is_ok());
    assert!(PLAINTEXT_CACHE_NOTICE.contains("unencrypted"));
    assert!(PLAINTEXT_CACHE_NOTICE.contains("backup"));
}

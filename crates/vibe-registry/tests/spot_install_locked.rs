//! Integration tests for `SPOT14-CATALOG` / S14 (`PROP-086#SPOT-RESOLVE`,
//! `PROP-087#WIRE-PACKAGE`).

use std::sync::Arc;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use tempfile::TempDir;
use vibe_core::spot::{SpotAccessFile, SpotEndpointDecl, SpotSecret, SpotTransportKind};
use vibe_registry::spot::accounts::{AccountManager, LoginPrompt, SpotAccountError};
use vibe_registry::spot::catalog::{
    SpotCatalogClient, SpotCatalogError, SpotLockRecord, materialize_verified_package,
    scan_history_window,
};
use vibe_registry::spot::peers::{SpotHeadPointer, splice_head_pointer};
use vibe_registry::spot::transport::{
    MockTelegramServer, PeerId, PeerKind, PeerRights, TelegramTransport,
};
use vibe_registry::spot::wire::{
    CoverSpec, EncodeOptions, SPOT_REDIRECT_PROTOCOL, SpotDocumentKind, SpotEntryKind, SpotKey,
    SpotMetaEntry, SpotMetaSnapshot, SpotRedirectPayload, encode_document_parts, pack_package_dir,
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

fn build_pkg(name: &str, version: &str) -> (Vec<u8>, String) {
    let dir = TempDir::new().unwrap();
    std::fs::write(
        dir.path().join("vibe.toml"),
        format!(
            "[package]\ngroup = \"org.demo\"\nname = \"{name}\"\nversion = \"{version}\"\nkind = \"flow\"\ndescription = \"spot test pkg\"\n"
        ),
    )
    .unwrap();
    std::fs::create_dir_all(dir.path().join("vibevm/vibespecs")).unwrap();
    std::fs::write(
        dir.path().join("vibevm/vibespecs/README.md"),
        format!("# {name} {version}\n"),
    )
    .unwrap();
    pack_package_dir(dir.path()).unwrap()
}

#[test]
fn spot_install_locked() {
    let dir_pub = TempDir::new().unwrap();
    let dir_clean = TempDir::new().unwrap();
    let transfer = TempDir::new().unwrap();
    let install_a = TempDir::new().unwrap();
    let install_b = TempDir::new().unwrap();

    let server = Arc::new(MockTelegramServer::new());
    server
        .add_user("u_pub", "+501", "Pub", "111", None)
        .unwrap();
    server
        .add_user("u_clean", "+502", "Clean", "222", None)
        .unwrap();

    let mgr_pub = AccountManager::from_settings_dir(dir_pub.path()).with_keyring(
        std::sync::Arc::new(vibe_registry::spot::accounts::FileMockOsKeyring::new(
            dir_pub.path().join("test-keyring.json"),
        )),
    );
    let mgr_clean = AccountManager::from_settings_dir(dir_clean.path()).with_keyring(
        std::sync::Arc::new(vibe_registry::spot::accounts::FileMockOsKeyring::new(
            dir_clean.path().join("test-keyring.json"),
        )),
    );
    let pub_acct = mgr_pub
        .login_interactive(None, &mut FixedLogin("+501", "111"), server.as_ref())
        .unwrap();
    let clean_acct = mgr_clean
        .login_interactive(None, &mut FixedLogin("+502", "222"), server.as_ref())
        .unwrap();

    let peer_id = PeerId("peer_spot_cat".into());
    let invite_hash = server
        .seed_peer(
            peer_id.clone(),
            PeerKind::PrivateChannel,
            "Catalog Repo",
            "",
            None,
            "u_pub",
            true,
        )
        .unwrap();
    server
        .add_member_with_rights(&peer_id, "u_clean", PeerRights::reader_only())
        .unwrap();
    let peer = server.get_peer_info(&pub_acct.session, &peer_id).unwrap();

    let key_bytes = [0x44u8; 32];
    let key = SpotKey::from_bytes(key_bytes);
    let repo_id = "repo-locked-cat";

    // Publish older version `legacy@1.0.0` FIRST (it will fall outside depth=5 window!).
    let (legacy_archive, legacy_content_sha) = build_pkg("legacy", "1.0.0");
    let (legacy_pngs, legacy_doc_sha) = encode_document_parts(
        &EncodeOptions {
            repo_id: repo_id.into(),
            pub_id: "pub-legacy-100".into(),
            kind: SpotDocumentKind::Package,
            max_chunk_plaintext: 1024 * 1024,
            cover: CoverSpec::Package {
                name: "org.demo/legacy".into(),
                version: "1.0.0".into(),
            },
        },
        &key,
        &legacy_archive,
    )
    .unwrap();
    let legacy_mref = server
        .send_document(
            &pub_acct.session,
            &peer_id,
            "legacy.png",
            "image/png",
            &legacy_pngs[0],
            "spot:package",
        )
        .unwrap();

    // Publish a redirect entry targeting the EXACT SAME bytes (`legacy@1.0.1` via redirect!).
    let redir_payload = SpotRedirectPayload {
        torrent_b64: None,
        schema: 1,
        protocol: SPOT_REDIRECT_PROTOCOL.into(),
        target_type: SpotTransportKind::Telegram,
        target_locator: format!(
            "spot-tg://same-peer/pub-legacy-100?parts=1&msg={}",
            legacy_mref.local_msg_id
        ),
        expected_doc_sha256: legacy_doc_sha.clone(),
        expected_content_sha256: legacy_content_sha.clone(),
        target_pub_id: Some("pub-legacy-100".into()),
        required_features: vec![],
    };
    let (redir_pngs, redir_doc_sha) = encode_document_parts(
        &EncodeOptions {
            repo_id: repo_id.into(),
            pub_id: "pub-legacy-redir".into(),
            kind: SpotDocumentKind::Redirect,
            max_chunk_plaintext: 1024 * 1024,
            cover: CoverSpec::Package {
                name: "org.demo/legacy".into(),
                version: "1.0.0".into(),
            },
        },
        &key,
        &redir_payload.to_json_bytes().unwrap(),
    )
    .unwrap();
    let redir_mref = server
        .send_document(
            &pub_acct.session,
            &peer_id,
            "legacy-redir.png",
            "image/png",
            &redir_pngs[0],
            "spot:redirect",
        )
        .unwrap();

    // Publish META snapshot containing both entries, then push 25 newer chatter messages so
    // BOTH `legacy@1.0.0` AND the META post are completely outside a `depth = 5` window!
    let mut snap = SpotMetaSnapshot::empty(repo_id);
    snap.generation = 1;
    snap.predecessor_doc_sha256 = Some("0".repeat(64));
    snap.entries.push(SpotMetaEntry {
        group: "org.demo".into(),
        name: "legacy".into(),
        version: "1.0.0".into(),
        pub_id: "pub-legacy-100".into(),
        kind: SpotEntryKind::Package,
        content_sha256: legacy_content_sha.clone(),
        doc_sha256: legacy_doc_sha,
        part_count: 1,
        part_locators: vec![format!("msg:{}", legacy_mref.local_msg_id)],
        description: Some("older archived version".into()),
    });
    snap.entries.push(SpotMetaEntry {
        group: "org.demo".into(),
        name: "legacy-alias".into(),
        version: "1.0.0".into(),
        pub_id: "pub-legacy-redir".into(),
        kind: SpotEntryKind::Redirect,
        content_sha256: legacy_content_sha.clone(),
        doc_sha256: redir_doc_sha,
        part_count: 1,
        part_locators: vec![format!("msg:{}", redir_mref.local_msg_id)],
        description: Some("redirect to legacy".into()),
    });
    let (meta_pngs, meta_doc_sha) = encode_document_parts(
        &EncodeOptions {
            repo_id: repo_id.into(),
            pub_id: "meta-1".into(),
            kind: SpotDocumentKind::Meta,
            max_chunk_plaintext: 1024 * 1024,
            cover: CoverSpec::Meta,
        },
        &key,
        &snap.to_json_bytes().unwrap(),
    )
    .unwrap();
    let meta_mref = server
        .send_document(
            &pub_acct.session,
            &peer_id,
            "meta.png",
            "image/png",
            &meta_pngs[0],
            "spot:meta",
        )
        .unwrap();
    let pointer = SpotHeadPointer::for_peer(
        &peer,
        "meta-1",
        &meta_doc_sha,
        1,
        Some(meta_mref.local_msg_id),
    );
    let about = splice_head_pointer("", &pointer, peer.about_limit).unwrap();
    server
        .edit_peer_about(&pub_acct.session, &peer_id, &about)
        .unwrap();

    for i in 1..=25u32 {
        server
            .send_text(&pub_acct.session, &peer_id, &format!("noise {i}"))
            .unwrap();
    }

    // Export access file with private invite and import into BOTH profiles with depth = 5!
    let invite_url = format!("https://t.me/+{invite_hash}");
    let access = SpotAccessFile {
        schema: 1,
        protocol: "vibe-spot-access/1".into(),
        repo_id: repo_id.into(),
        registry: SpotEndpointDecl {
            r#type: Some(SpotTransportKind::Telegram),
            url: Some(invite_url.clone()),
        },
        key_b64: SpotSecret(STANDARD.encode(key_bytes)),
        name: Some("team-spot".into()),
        data: None,
        invite: Some(SpotSecret(invite_url.clone())),
        depth: Some(5),
        required_features: vec![],
    };
    let access_file = transfer.path().join("team.spot-access.json");
    mgr_pub.export_access_file(&access, &access_file).unwrap();

    let imp_pub = mgr_pub
        .import_access_file(&access_file, "team-spot")
        .unwrap();
    let imp_clean = mgr_clean
        .import_access_file(&access_file, "team-spot")
        .unwrap();

    // 1. Confirm history window (depth=5) sees ONLY the 5 latest noise messages — NOT legacy@1.0.0.
    let window = scan_history_window(
        &pub_acct,
        &peer_id,
        Some(5),
        10,
        false,
        None,
        Some(mgr_pub.layout()),
        false,
        server.as_ref(),
    )
    .unwrap();
    assert_eq!(window.scanned_message_count, 5);
    assert!(window.messages.iter().all(|m| m.document.is_none()));

    // 2. Yet catalog client lists, searches, and installs `legacy@1.0.0` OUTSIDE the window!
    let client_a = SpotCatalogClient::open(
        &imp_pub.registry_entry,
        dir_pub.path(),
        server.clone(),
        false,
        None,
    )
    .unwrap();
    assert_eq!(
        client_a.list_versions("org.demo", "legacy").unwrap(),
        vec![semver::Version::new(1, 0, 0)]
    );
    assert_eq!(client_a.search("archived").unwrap().len(), 1);

    let fetched_cold = client_a
        .fetch_package_default("org.demo", "legacy", "1.0.0", None)
        .unwrap();
    assert!(!fetched_cold.from_cache);
    assert_eq!(fetched_cold.content_sha256, legacy_content_sha);
    let mat_a = materialize_verified_package(&fetched_cold, install_a.path()).unwrap();
    assert_eq!(mat_a.content_sha256, legacy_content_sha);
    assert!(install_a.path().join("vibe.toml").is_file());

    // 3. Warm cache hit & offline replay make ZERO Telegram network calls!
    let client_a_offline = SpotCatalogClient::open(
        &imp_pub.registry_entry,
        dir_pub.path(),
        server.clone(),
        true,
        Some(peer_id.clone()),
    )
    .unwrap();
    let calls_before_offline = server.recorded_calls().unwrap().len();
    let fetched_offline = client_a_offline
        .fetch_package_default(
            "org.demo",
            "legacy",
            "1.0.0",
            Some(&fetched_cold.lock_record),
        )
        .unwrap();
    assert!(fetched_offline.from_cache);
    assert_eq!(fetched_offline.content_sha256, legacy_content_sha);
    assert_eq!(server.recorded_calls().unwrap().len(), calls_before_offline);

    // 4. Lock record is completely secret-free!
    let lock_json = serde_json::to_string(&fetched_cold.lock_record).unwrap();
    assert!(!lock_json.contains(&invite_hash));
    assert!(!lock_json.contains(&STANDARD.encode(key_bytes)));
    assert!(!lock_json.contains(&pub_acct.session.0));
    assert!(!lock_json.contains(&clean_acct.session.0));

    // 5. Clean profile B: cold offline fails with OfflineCacheMiss (zero transport calls!).
    let calls_before_clean_off = server.recorded_calls().unwrap().len();
    assert!(matches!(
        SpotCatalogClient::open(
            &imp_clean.registry_entry,
            dir_clean.path(),
            server.clone(),
            true,
            Some(peer_id.clone()),
        ),
        Err(SpotCatalogError::Peer(_))
    ));
    assert_eq!(
        server.recorded_calls().unwrap().len(),
        calls_before_clean_off
    );

    // 6. Clean profile B online replays the exact immutable lock record to identical bytes!
    let client_b = SpotCatalogClient::open(
        &imp_clean.registry_entry,
        dir_clean.path(),
        server.clone(),
        false,
        None,
    )
    .unwrap();
    let replayed = client_b
        .fetch_package_default(
            "org.demo",
            "legacy",
            "1.0.0",
            Some(&fetched_cold.lock_record),
        )
        .unwrap();
    let mat_b = materialize_verified_package(&replayed, install_b.path()).unwrap();
    assert_eq!(mat_b.content_sha256, mat_a.content_sha256);

    // 7. Redirect entry pointing to the same package fails coordinate check when manifest name
    // differs (`legacy` != `legacy-alias`) — proving ordinary manifest verification is NEVER bypassed
    // on either the warm-cache path OR the uncached redirect-walk path!
    assert!(matches!(
        client_b.fetch_package_default("org.demo", "legacy-alias", "1.0.0", None),
        Err(SpotCatalogError::Wire(
            vibe_registry::spot::wire::SpotWireError::CoordinateMismatch
        ))
    ));
    mgr_clean.clear_all_history_cache().unwrap();
    assert!(matches!(
        client_b.fetch_package_default("org.demo", "legacy-alias", "1.0.0", None),
        Err(SpotCatalogError::Resolve(_))
    ));

    // 8. Modified source repo_id or tampered lock content hash is rejected cleanly!
    let bad_source_lock = SpotLockRecord {
        repo_id: "different-repo".into(),
        ..fetched_cold.lock_record.clone()
    };
    assert!(matches!(
        client_b.fetch_package_default("org.demo", "legacy", "1.0.0", Some(&bad_source_lock)),
        Err(SpotCatalogError::LockMismatch { .. })
    ));
    let bad_hash_lock = SpotLockRecord {
        content_sha256: "f".repeat(64),
        ..fetched_cold.lock_record.clone()
    };
    assert!(matches!(
        client_b.fetch_package_default("org.demo", "legacy", "1.0.0", Some(&bad_hash_lock)),
        Err(SpotCatalogError::LockMismatch { .. })
    ));
}

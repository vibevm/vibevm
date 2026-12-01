//! Integration tests for `SPOT14-REDIRECT` / S13 (`PROP-087#WIRE-REDIRECT`, `#WIRE-WALK`).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use tempfile::TempDir;
use vibe_core::spot::SpotTransportKind;
use vibe_registry::spot::accounts::{AccountManager, LoginPrompt, SpotAccountError};
use vibe_registry::spot::resolve::{
    AllowAllRedirectPolicy, RedirectSourcePolicy, SameRepoTelegramHandler, SpotRedirectDispatcher,
    SpotResolveError, SpotTargetHandler, TargetFetchOutcome, TargetFetchRequest, WalkBudgets,
};
use vibe_registry::spot::transport::{MockTelegramServer, PeerId, PeerKind, TelegramTransport};
use vibe_registry::spot::wire::{
    CoverSpec, EncodeOptions, SPOT_REDIRECT_PROTOCOL, SpotDocumentKind, SpotEntryKind, SpotKey,
    SpotMetaEntry, SpotRedirectPayload, encode_document_parts, pack_package_dir,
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

fn build_sample_package_archive() -> (Vec<u8>, String) {
    let dir = TempDir::new().unwrap();
    std::fs::write(
        dir.path().join("vibe.toml"),
        "[package]\ngroup = \"org.demo\"\nname = \"redir-pkg\"\nversion = \"1.0.0\"\nkind = \"flow\"\ndescription = \"demo\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(dir.path().join("vibevm/vibespecs")).unwrap();
    std::fs::write(dir.path().join("vibevm/vibespecs/README.md"), "# Demo\n").unwrap();
    pack_package_dir(dir.path()).unwrap()
}

struct MockExtensibleHandler {
    archive_bytes: Vec<u8>,
    doc_sha256: String,
    hits: AtomicUsize,
}

impl SpotTargetHandler for MockExtensibleHandler {
    fn canonical_target_id(&self, locator: &str, _target_pub_id: Option<&str>) -> String {
        format!("mock-alt:{}", locator.trim())
    }

    fn fetch(&self, req: &TargetFetchRequest<'_>) -> Result<TargetFetchOutcome, SpotResolveError> {
        if req.offline {
            return Err(SpotResolveError::OfflineNetworkForbidden { hop: req.hop });
        }
        self.hits.fetch_add(1, Ordering::SeqCst);
        Ok(TargetFetchOutcome::TerminalPackage {
            archive_bytes: self.archive_bytes.clone(),
            actual_doc_sha256: self.doc_sha256.clone(),
            bytes_fetched: self.archive_bytes.len(),
        })
    }
}

struct DenySecondHopPolicy;
impl RedirectSourcePolicy for DenySecondHopPolicy {
    fn check_target(
        &self,
        _target_type: SpotTransportKind,
        _canonical_target: &str,
        hop: usize,
    ) -> Result<(), SpotResolveError> {
        if hop >= 2 {
            return Err(SpotResolveError::SourcePolicyDenied {
                hop,
                reason: "policy blocks hop 2".into(),
            });
        }
        Ok(())
    }
}

#[test]
fn spot_redirect_chain() {
    let settings = TempDir::new().unwrap();
    let mgr = AccountManager::from_settings_dir(settings.path()).with_keyring(std::sync::Arc::new(
        vibe_registry::spot::accounts::FileMockOsKeyring::new(
            settings.path().join("test-keyring.json"),
        ),
    ));
    let server = MockTelegramServer::new();
    server
        .add_user("u_pub", "+301", "Publisher", "111", None)
        .unwrap();
    let acct = mgr
        .login_interactive(None, &mut FixedLogin("+301", "111"), &server)
        .unwrap();

    let peer_id = PeerId("peer_redir_ch".into());
    server
        .seed_peer(
            peer_id.clone(),
            PeerKind::PrivateChannel,
            "Redirect Channel",
            "",
            None,
            "u_pub",
            true,
        )
        .unwrap();
    let peer = server.get_peer_info(&acct.session, &peer_id).unwrap();
    let key = SpotKey::from_bytes([0x99u8; 32]);
    let repo_id = "repo-redir";

    let (archive_bytes, expected_content_sha) = build_sample_package_archive();

    // Publish terminal package PNG in Telegram.
    let (pkg_pngs, pkg_doc_sha) = encode_document_parts(
        &EncodeOptions {
            repo_id: repo_id.into(),
            pub_id: "pub-terminal".into(),
            kind: SpotDocumentKind::Package,
            max_chunk_plaintext: 1024 * 1024,
            cover: CoverSpec::Package {
                name: "org.demo/redir-pkg".into(),
                version: "1.0.0".into(),
            },
        },
        &key,
        &archive_bytes,
    )
    .unwrap();
    let pkg_mref = server
        .send_document(
            &acct.session,
            &peer_id,
            "terminal.png",
            "image/png",
            &pkg_pngs[0],
            "spot:package",
        )
        .unwrap();

    // Publish Hop 2: Telegram redirect -> terminal package.
    let redir2 = SpotRedirectPayload {
        torrent_b64: None,
        schema: 1,
        protocol: SPOT_REDIRECT_PROTOCOL.into(),
        target_type: SpotTransportKind::Telegram,
        target_locator: format!(
            "spot-tg://peer_redir_ch/pub-terminal?parts=1&msg={}",
            pkg_mref.local_msg_id
        ),
        expected_doc_sha256: pkg_doc_sha.clone(),
        expected_content_sha256: expected_content_sha.clone(),
        target_pub_id: Some("pub-terminal".into()),
        required_features: vec![],
    };
    let (redir2_pngs, redir2_doc_sha) = encode_document_parts(
        &EncodeOptions {
            repo_id: repo_id.into(),
            pub_id: "pub-redir-2".into(),
            kind: SpotDocumentKind::Redirect,
            max_chunk_plaintext: 1024 * 1024,
            cover: CoverSpec::Package {
                name: "org.demo/redir-pkg".into(),
                version: "1.0.0".into(),
            },
        },
        &key,
        &redir2.to_json_bytes().unwrap(),
    )
    .unwrap();
    let redir2_mref = server
        .send_document(
            &acct.session,
            &peer_id,
            "redir2.png",
            "image/png",
            &redir2_pngs[0],
            "spot:redirect",
        )
        .unwrap();

    // Publish Hop 1: Telegram redirect -> Hop 2 (using same-peer alias!).
    let redir1 = SpotRedirectPayload {
        torrent_b64: None,
        schema: 1,
        protocol: SPOT_REDIRECT_PROTOCOL.into(),
        target_type: SpotTransportKind::Telegram,
        target_locator: format!(
            "spot-tg://same-peer/pub-redir-2?parts=1&msg={}",
            redir2_mref.local_msg_id
        ),
        expected_doc_sha256: redir2_doc_sha.clone(),
        expected_content_sha256: expected_content_sha.clone(),
        target_pub_id: Some("pub-redir-2".into()),
        required_features: vec![],
    };
    let (redir1_pngs, redir1_doc_sha) = encode_document_parts(
        &EncodeOptions {
            repo_id: repo_id.into(),
            pub_id: "pub-redir-1".into(),
            kind: SpotDocumentKind::Redirect,
            max_chunk_plaintext: 1024 * 1024,
            cover: CoverSpec::Package {
                name: "org.demo/redir-pkg".into(),
                version: "1.0.0".into(),
            },
        },
        &key,
        &redir1.to_json_bytes().unwrap(),
    )
    .unwrap();

    let mut dispatcher = SpotRedirectDispatcher::new();
    dispatcher.register(
        SpotTransportKind::Telegram,
        SameRepoTelegramHandler {
            account: &acct,
            peer: &peer,
            repo_id,
            key: &key,
            storage: Some(mgr.layout()),
            transport: &server,
        },
    );

    // 1. Direct Telegram package (0 hops).
    let direct_entry = SpotMetaEntry {
        group: "org.demo".into(),
        name: "redir-pkg".into(),
        version: "1.0.0".into(),
        pub_id: "pub-terminal".into(),
        kind: SpotEntryKind::Package,
        content_sha256: expected_content_sha.clone(),
        doc_sha256: pkg_doc_sha.clone(),
        part_count: 1,
        part_locators: vec![format!("msg:{}", pkg_mref.local_msg_id)],
        description: None,
    };
    let direct_res = dispatcher
        .resolve_entry(
            &direct_entry,
            &[pkg_pngs[0].as_slice()],
            repo_id,
            &key,
            "telegram:peer_redir_ch:pub-terminal".into(),
            &WalkBudgets::default(),
            &AllowAllRedirectPolicy,
            false,
        )
        .unwrap();
    assert_eq!(direct_res.hops_followed, 0);
    assert_eq!(direct_res.content_sha256, expected_content_sha);

    // 2. Two-hop chain: Telegram redirect -> Telegram redirect -> terminal package!
    let chain_entry = SpotMetaEntry {
        group: "org.demo".into(),
        name: "redir-pkg".into(),
        version: "1.0.0".into(),
        pub_id: "pub-redir-1".into(),
        kind: SpotEntryKind::Redirect,
        content_sha256: expected_content_sha.clone(),
        doc_sha256: redir1_doc_sha.clone(),
        part_count: 1,
        part_locators: vec!["pub:pub-redir-1:part:0".into()],
        description: None,
    };
    let chain_res = dispatcher
        .resolve_entry(
            &chain_entry,
            &[redir1_pngs[0].as_slice()],
            repo_id,
            &key,
            "telegram:peer_redir_ch:pub-redir-1".into(),
            &WalkBudgets::default(),
            &AllowAllRedirectPolicy,
            false,
        )
        .unwrap();
    assert_eq!(chain_res.hops_followed, 2);
    assert_eq!(chain_res.content_sha256, direct_res.content_sha256);
    assert_eq!(chain_res.archive_bytes, direct_res.archive_bytes);

    // 3. Offline replay of the exact same 2-hop chain uses verified cache with ZERO Telegram calls!
    let calls_before_offline = server.recorded_calls().unwrap().len();
    let offline_res = dispatcher
        .resolve_entry(
            &chain_entry,
            &[redir1_pngs[0].as_slice()],
            repo_id,
            &key,
            "telegram:peer_redir_ch:pub-redir-1".into(),
            &WalkBudgets::default(),
            &AllowAllRedirectPolicy,
            true,
        )
        .unwrap();
    assert_eq!(offline_res.content_sha256, expected_content_sha);
    assert_eq!(server.recorded_calls().unwrap().len(), calls_before_offline);

    // 4. Cold offline cache fails cleanly with zero Telegram calls.
    mgr.clear_all_history_cache().unwrap();
    let calls_before_miss = server.recorded_calls().unwrap().len();
    assert!(matches!(
        dispatcher.resolve_entry(
            &chain_entry,
            &[redir1_pngs[0].as_slice()],
            repo_id,
            &key,
            "telegram:peer_redir_ch:pub-redir-1".into(),
            &WalkBudgets::default(),
            &AllowAllRedirectPolicy,
            true,
        ),
        Err(SpotResolveError::OfflineNetworkForbidden { hop: 1 })
    ));
    assert_eq!(server.recorded_calls().unwrap().len(), calls_before_miss);

    // 5. Hop limit, byte budget, and source policy are enforced cleanly.
    assert!(matches!(
        dispatcher.resolve_entry(
            &chain_entry,
            &[redir1_pngs[0].as_slice()],
            repo_id,
            &key,
            "telegram:peer_redir_ch:pub-redir-1".into(),
            &WalkBudgets {
                max_hops: 1,
                ..Default::default()
            },
            &AllowAllRedirectPolicy,
            false,
        ),
        Err(SpotResolveError::HopLimitExceeded { max_hops: 1 })
    ));
    assert!(matches!(
        dispatcher.resolve_entry(
            &chain_entry,
            &[redir1_pngs[0].as_slice()],
            repo_id,
            &key,
            "telegram:peer_redir_ch:pub-redir-1".into(),
            &WalkBudgets {
                max_total_bytes: 512,
                max_duration: Duration::from_secs(10),
                ..Default::default()
            },
            &AllowAllRedirectPolicy,
            false,
        ),
        Err(SpotResolveError::ByteBudgetExceeded { .. })
    ));
    assert!(matches!(
        dispatcher.resolve_entry(
            &chain_entry,
            &[redir1_pngs[0].as_slice()],
            repo_id,
            &key,
            "telegram:peer_redir_ch:pub-redir-1".into(),
            &WalkBudgets::default(),
            &DenySecondHopPolicy,
            false,
        ),
        Err(SpotResolveError::SourcePolicyDenied { hop: 2, .. })
    ));

    // 6. Alias cycle (`pub-cyc-a` -> `same-peer/pub-cyc-a`) is caught before refetching!
    let cyc = SpotRedirectPayload {
        torrent_b64: None,
        schema: 1,
        protocol: SPOT_REDIRECT_PROTOCOL.into(),
        target_type: SpotTransportKind::Telegram,
        target_locator: "spot-tg://same-peer/pub-cyc-a".into(),
        expected_doc_sha256: "c".repeat(64),
        expected_content_sha256: expected_content_sha.clone(),
        target_pub_id: Some("pub-cyc-a".into()),
        required_features: vec![],
    };
    let (cyc_pngs, cyc_sha) = encode_document_parts(
        &EncodeOptions {
            repo_id: repo_id.into(),
            pub_id: "pub-cyc-a".into(),
            kind: SpotDocumentKind::Redirect,
            max_chunk_plaintext: 1024 * 1024,
            cover: CoverSpec::Meta,
        },
        &key,
        &cyc.to_json_bytes().unwrap(),
    )
    .unwrap();
    let cyc_entry = SpotMetaEntry {
        pub_id: "pub-cyc-a".into(),
        doc_sha256: cyc_sha,
        ..chain_entry.clone()
    };
    assert!(matches!(
        dispatcher.resolve_entry(
            &cyc_entry,
            &[cyc_pngs[0].as_slice()],
            repo_id,
            &key,
            "telegram:peer_redir_ch:pub-cyc-a".into(),
            &WalkBudgets::default(),
            &AllowAllRedirectPolicy,
            false,
        ),
        Err(SpotResolveError::CycleDetected { hop: 1, .. })
    ));

    // 7. Foreign Telegram peer boundary refuses without forwarding repo key or account.
    let foreign_redir = SpotRedirectPayload {
        torrent_b64: None,
        schema: 1,
        protocol: SPOT_REDIRECT_PROTOCOL.into(),
        target_type: SpotTransportKind::Telegram,
        target_locator: "spot-tg://foreign_untrusted_peer/pub-x".into(),
        expected_doc_sha256: "d".repeat(64),
        expected_content_sha256: expected_content_sha.clone(),
        target_pub_id: Some("pub-x".into()),
        required_features: vec![],
    };
    let (for_pngs, for_sha) = encode_document_parts(
        &EncodeOptions {
            repo_id: repo_id.into(),
            pub_id: "pub-foreign".into(),
            kind: SpotDocumentKind::Redirect,
            max_chunk_plaintext: 1024 * 1024,
            cover: CoverSpec::Meta,
        },
        &key,
        &foreign_redir.to_json_bytes().unwrap(),
    )
    .unwrap();
    let for_entry = SpotMetaEntry {
        pub_id: "pub-foreign".into(),
        doc_sha256: for_sha,
        ..chain_entry.clone()
    };
    let calls_before_foreign = server.recorded_calls().unwrap().len();
    assert!(matches!(
        dispatcher.resolve_entry(
            &for_entry,
            &[for_pngs[0].as_slice()],
            repo_id,
            &key,
            "telegram:peer_redir_ch:pub-foreign".into(),
            &WalkBudgets::default(),
            &AllowAllRedirectPolicy,
            false,
        ),
        Err(SpotResolveError::ForeignTargetBoundary { hop: 1 })
    ));
    assert_eq!(server.recorded_calls().unwrap().len(), calls_before_foreign);

    // 8. Torrent redirect fails with UnsupportedTargetType and ZERO peer traffic on default dispatcher.
    let torrent_doc_sha = "e".repeat(64);
    let torrent_redir = SpotRedirectPayload {
        torrent_b64: None,
        schema: 1,
        protocol: SPOT_REDIRECT_PROTOCOL.into(),
        target_type: SpotTransportKind::Torrent,
        target_locator: "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567".into(),
        expected_doc_sha256: torrent_doc_sha.clone(),
        expected_content_sha256: expected_content_sha.clone(),
        target_pub_id: None,
        required_features: vec![],
    };
    let (tor_pngs, tor_sha) = encode_document_parts(
        &EncodeOptions {
            repo_id: repo_id.into(),
            pub_id: "pub-to-torrent".into(),
            kind: SpotDocumentKind::Redirect,
            max_chunk_plaintext: 1024 * 1024,
            cover: CoverSpec::Meta,
        },
        &key,
        &torrent_redir.to_json_bytes().unwrap(),
    )
    .unwrap();
    let tor_entry = SpotMetaEntry {
        pub_id: "pub-to-torrent".into(),
        doc_sha256: tor_sha,
        ..chain_entry.clone()
    };
    let calls_before_torrent = server.recorded_calls().unwrap().len();
    assert!(matches!(
        dispatcher.resolve_entry(
            &tor_entry,
            &[tor_pngs[0].as_slice()],
            repo_id,
            &key,
            "telegram:peer_redir_ch:pub-to-torrent".into(),
            &WalkBudgets::default(),
            &AllowAllRedirectPolicy,
            false,
        ),
        Err(SpotResolveError::UnsupportedTargetType {
            target_type: SpotTransportKind::Torrent,
            hop: 1,
        })
    ));
    assert_eq!(server.recorded_calls().unwrap().len(), calls_before_torrent);

    // 9. Extensible dispatcher: registering a mock handler resolves the SAME redirect without
    // modifying META parsing or the Telegram reader core!
    let mut ext_dispatcher = SpotRedirectDispatcher::new();
    ext_dispatcher.register(
        SpotTransportKind::Torrent,
        MockExtensibleHandler {
            archive_bytes: archive_bytes.clone(),
            doc_sha256: torrent_doc_sha,
            hits: AtomicUsize::new(0),
        },
    );
    let ext_res = ext_dispatcher
        .resolve_entry(
            &tor_entry,
            &[tor_pngs[0].as_slice()],
            repo_id,
            &key,
            "telegram:peer_redir_ch:pub-to-torrent".into(),
            &WalkBudgets::default(),
            &AllowAllRedirectPolicy,
            false,
        )
        .unwrap();
    assert_eq!(ext_res.hops_followed, 1);
    assert_eq!(ext_res.content_sha256, expected_content_sha);

    // 10. Digest mismatch at hop 1 is caught cleanly.
    let mut bad_hash_dispatcher = SpotRedirectDispatcher::new();
    bad_hash_dispatcher.register(
        SpotTransportKind::Torrent,
        MockExtensibleHandler {
            archive_bytes,
            doc_sha256: "f".repeat(64),
            hits: AtomicUsize::new(0),
        },
    );
    assert!(matches!(
        bad_hash_dispatcher.resolve_entry(
            &tor_entry,
            &[tor_pngs[0].as_slice()],
            repo_id,
            &key,
            "telegram:peer_redir_ch:pub-to-torrent".into(),
            &WalkBudgets::default(),
            &AllowAllRedirectPolicy,
            false,
        ),
        Err(SpotResolveError::DocDigestMismatch { hop: 1 })
    ));
}

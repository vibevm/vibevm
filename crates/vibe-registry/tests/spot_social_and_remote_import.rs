//! Access documents are selected unambiguously and never unpacked to disk.
use std::io::{Cursor, Write};
use vibe_registry::spot::{
    access_source::extract_access_file_from_bytes,
    format_social_telegram_url as format_url, normalize_social_spot_url as normalize,
    peers::{TelegramTarget, parse_telegram_target},
    share_link::parse_telegram_message_link,
};
#[test]
fn text_coordinates_are_exact_and_invites_are_not_printable() {
    for (suffix, path) in [
        ("Team_1", "team_1"),
        ("Team-42", "team/42"),
        ("Team-1-42", "team/1/42"),
        ("c-99", "c/99"),
        ("c-99-42", "c/99/42"),
        ("c-99-7-42", "c/99/7/42"),
        ("i-hash-a_b", "+hash-a_b"),
    ] {
        let raw = format!("spot-telegram-{suffix}");
        let url = format!("https://t.me/{path}");
        assert_eq!(normalize(&raw).as_deref(), Some(url.as_str()));
        if suffix.starts_with("i-") {
            assert!(format_url(&url).is_none());
            assert_eq!(
                parse_telegram_target(&raw).unwrap(),
                TelegramTarget::PrivateInviteHash("hash-a_b".into())
            );
            assert!(!format!("{:?}", parse_telegram_target(&raw).unwrap()).contains("hash-a_b"));
        } else {
            assert_eq!(normalize(&format_url(&url).unwrap()), Some(url));
        }
    }
    for bad in [
        "i-",
        "c-0",
        "c-abc",
        "joinchat-1",
        "a",
        "xx-1-2-3",
        "xx-",
        " xx",
        "xx.wa",
        "xx://bad",
        "@xx",
        "xx\\z",
        "xx?f",
        "xx#f",
        "xx/1",
        "c-9223372036854775808",
        "xx-18446744073709551616",
    ] {
        assert!(normalize(&format!("spot-telegram-{bad}")).is_none());
    }
    for raw in ["spot-telegram-Team", "spot-telegram-i-hash-a_b"] {
        assert!(parse_telegram_message_link(raw).is_none());
    }
    let peer = vibe_registry::spot::CanonicalPeer::PrivateInviteHash("hash-a_b".into());
    assert_eq!(peer.to_string(), "[REDACTED]");
    assert_eq!(format!("{peer:?}"), "[REDACTED]");
}
fn zip(entries: &[(&str, &[u8], bool)]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for &(n, b, link) in entries {
        let o = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        if link {
            z.add_symlink(n, "access", o).unwrap();
        } else {
            z.start_file(n, o).unwrap();
            z.write_all(b).unwrap();
        }
    }
    z.finish().unwrap().into_inner()
}
#[test]
fn access_zip_is_bounded_and_unambiguous() {
    let json=br#"{"schema":1,"protocol":"vibe-spot-access/1","repo_id":"demo","key_b64":"REREREREREREREREREREREREREREREREREREREREREQ=","registry":{"type":"telegram","url":"https://t.me/teams"}}"#;
    for good in [
        json.to_vec(),
        zip(&[
            ("README", b"readme", false),
            ("nested/doc", json, false),
            ("__MACOSX/duplicate", json, false),
        ]),
    ] {
        assert_eq!(
            extract_access_file_from_bytes(&good).unwrap().repo_id,
            "demo"
        );
    }
    let names: Vec<String> = (0..33).map(|i| format!("file{i}")).collect();
    let too_many: Vec<_> = names
        .iter()
        .map(|name| (name.as_str(), json.as_slice(), false))
        .collect();
    assert!(extract_access_file_from_bytes(&zip(&too_many)).is_err());
    for bad in [
        Vec::new(),
        b"malformed-secret-canary".to_vec(),
        zip(&[("a", b"no", false)]),
        zip(&[("a", json, false), ("b", json, false)]),
        zip(&[("../bad", json, false)]),
        zip(&[("C:/bad", json, false)]),
        zip(&[("/bad", json, false)]),
        zip(&[("a", json, false), ("link", b"", true)]),
        vec![42; 2 * 1024 * 1024 + 1],
        zip(&[
            ("__MACOSX/too-large", &vec![0; 2 * 1024 * 1024 + 1], false),
            ("access", json, false),
        ]),
    ] {
        let e = extract_access_file_from_bytes(&bad).unwrap_err();
        assert!(!e.to_string().contains("canary"));
    }
}
use vibe_registry::spot::{
    accounts::{AccountManager, LoginPrompt, SpotAccountError},
    peers::{JoinConsentPrompt, SpotPeerError},
    publish::{CreateRepoRequest, PublishPackageRequest, create_spot_repo, publish_package},
    transport::{MockTelegramServer, PeerId, PeerKind, TelegramTransport},
    wire::{
        CoverSpec, EncodeOptions, SpotDocumentKind, SpotKey, SpotProtection, encode_document_parts,
        pack_package_dir,
    },
};
struct Prompt(&'static str);
impl LoginPrompt for Prompt {
    fn prompt_phone(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(Some(self.0.into()))
    }
    fn prompt_code(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(Some("111".into()))
    }
    fn prompt_2fa_password(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(None)
    }
}
impl JoinConsentPrompt for Prompt {
    fn confirm_join(&mut self, _: &str, _: PeerKind) -> Result<bool, SpotPeerError> {
        Ok(true)
    }
}
#[test]
fn remote_and_local_access_verify_repository_before_enrollment() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let server = MockTelegramServer::new();
    for (id, phone) in [("a", "+501"), ("b", "+502")] {
        server.add_user(id, phone, id, "111", None).unwrap();
    }
    let author = AccountManager::from_settings_dir(a.path()).with_keyring(std::sync::Arc::new(
        vibe_registry::spot::accounts::FileMockOsKeyring::new(a.path().join("test-keyring.json")),
    ));
    let reader = AccountManager::from_settings_dir(b.path()).with_keyring(std::sync::Arc::new(
        vibe_registry::spot::accounts::FileMockOsKeyring::new(b.path().join("test-keyring.json")),
    ));
    let aa = author
        .login_interactive(None, &mut Prompt("+501"), &server)
        .unwrap();
    reader
        .login_interactive(None, &mut Prompt("+502"), &server)
        .unwrap();
    let access = a.path().join("access.json");
    let created = create_spot_repo(
        &author,
        &aa,
        &CreateRepoRequest {
            data_endpoint: None,
            alias: "team".into(),
            kind: PeerKind::PrivateChannel,
            title: "Team".into(),
            initial_about: String::new(),
            repo_id: None,
            op_id: None,
            export_access_to: Some(access.clone()),
        },
        false,
        &server,
    )
    .unwrap();
    let json = std::fs::read(&access).unwrap();
    let doc = extract_access_file_from_bytes(&json).unwrap();
    let key = SpotKey::from_base64(&doc.key_b64.0).unwrap();
    let archive = zip(&[("repo.json", &json, false)]);
    let local = a.path().join("access.zip");
    std::fs::write(&local, &archive).unwrap();
    std::fs::write(
        dir.path().join("vibe.toml"),
        "[package]\ngroup='org.test'\nname='hello'\nversion='1.0.0'\nkind='flow'\n",
    )
    .unwrap();
    publish_package(
        &aa,
        author.layout(),
        &key,
        &PublishPackageRequest {
            torrent: None,
            filename: None,
            new_meta: false,
            zip: false,
            repo_id: created.repo_id.clone(),
            peer_id: created.peer.id.clone(),
            package_dir: dir.path().into(),
            custom_cover_png: None,
            description: None,
            max_chunk_plaintext: 1000,
            op_id: None,
            replace: false,
            delete_old: false,
            presentation_only_update: false,
        },
        false,
        &server,
    )
    .unwrap();
    let feed = PeerId("peer_77".into());
    server
        .seed_peer(
            feed.clone(),
            PeerKind::PublicChannel,
            "Feed",
            "",
            Some("feed".into()),
            "a",
            true,
        )
        .unwrap();
    let post = |id: &PeerId, bytes: &[u8]| {
        server
            .send_document(
                &aa.session,
                id,
                "doc",
                "application/octet-stream",
                bytes,
                "",
            )
            .unwrap()
            .local_msg_id
    };
    let j = post(&feed, &json);
    let z = post(&feed, &archive);
    let keylink = format!("spot-telegram-feed-{z}");
    for (n, source) in [
        ("json", format!("https://t.me/feed/{j}")),
        ("json2", format!("spot-telegram-feed-{j}")),
        ("zipped", keylink.clone()),
        ("local", local.to_str().unwrap().into()),
    ] {
        vibe_registry::spot::manager::import_spot_repo_from_source(
            &reader,
            &b.path().join("registry.toml"),
            n,
            &source,
            None,
            true,
            &mut Prompt("+502"),
            &mut Prompt("+502"),
            false,
            &server,
        )
        .unwrap();
    }
    let cfg = vibe_core::GlobalRegistryConfig::load_from(&b.path().join("registry.toml")).unwrap();
    let text = std::fs::read_to_string(b.path().join("registry.toml")).unwrap();
    assert!(!text.contains(&doc.key_b64.0));
    assert!(!text.contains(&doc.invite.unwrap().0));
    let transport = std::sync::Arc::new(server);
    let cat = vibe_registry::spot::catalog::SpotCatalogClient::open(
        &cfg.registries[0],
        b.path(),
        transport.clone(),
        false,
        None,
    )
    .unwrap();
    assert_eq!(cat.list_versions("org.test", "hello").unwrap().len(), 1);
    let (pkg, hash) = pack_package_dir(dir.path()).unwrap();
    assert_eq!(
        cat.fetch_package_default("org.test", "hello", "1.0.0", None)
            .unwrap()
            .content_sha256,
        hash
    );
    let (parts, _) = encode_document_parts(
        &EncodeOptions {
            repo_id: created.repo_id,
            pub_id: "pkg".into(),
            kind: SpotDocumentKind::Package,
            max_chunk_plaintext: 10000,
            cover: CoverSpec::Meta,
        },
        SpotProtection::Encrypted(key),
        &pkg,
    )
    .unwrap();
    let mid = transport
        .send_document(
            &aa.session,
            &created.peer.id,
            "pkg",
            "image/png",
            &parts[0],
            "",
        )
        .unwrap()
        .local_msg_id;
    let id = created.peer.id.0.strip_prefix("peer_").unwrap();
    let link = parse_telegram_message_link(&format!("spot-telegram-c-{id}-{mid}")).unwrap();
    let got = vibe_registry::spot::share_link::fetch_package_with_access_source(
        &link,
        b.path(),
        None,
        Some(&keylink),
        false,
        transport.as_ref(),
    )
    .unwrap();
    assert_eq!(got.stage.content_sha256(), hash);
}

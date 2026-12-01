//! Plain Spot is checksummed, not authenticated. Enrollment pins one suite.
use vibe_registry::spot::wire::{
    CoverSpec, EncodeOptions, SpotDocumentKind, SpotKey, SpotProtection, SpotWireError,
    VBSP_SUITE_PLAIN, decode_document_parts, encode_document_parts, extract_vbsp_chunk,
    inject_vbsp_chunk, inspect_png_header, render_default_cover,
};

#[test]
fn spot_plain_multipart_rejects_tamper_and_cross_suite_parts() {
    let opts = EncodeOptions {
        repo_id: "repo".into(),
        pub_id: "pub".into(),
        kind: SpotDocumentKind::Meta,
        max_chunk_plaintext: 4,
        cover: CoverSpec::Meta,
    };
    let data = b"multiple parts";
    let encrypted = SpotKey::from_bytes([7; 32]);
    let (pngs, _) = encode_document_parts(&opts, &SpotProtection::Plain, data).unwrap();
    let refs: Vec<_> = pngs.iter().rev().map(Vec::as_slice).collect();
    assert_eq!(
        inspect_png_header(refs[0]).unwrap().header.suite,
        VBSP_SUITE_PLAIN
    );
    let decode = |parts: &[&[u8]], mode: SpotProtection| {
        decode_document_parts(
            parts,
            mode,
            Some("repo"),
            Some("pub"),
            Some(SpotDocumentKind::Meta),
        )
    };
    assert_eq!(
        decode(&refs, SpotProtection::Plain).unwrap().plaintext,
        data
    );
    assert!(matches!(
        decode(&refs, (&encrypted).into()),
        Err(SpotWireError::UnsupportedSuite(0))
    ));
    let (sealed, _) = encode_document_parts(&opts, &encrypted, data).unwrap();
    assert!(matches!(
        decode(&[&sealed[0]], SpotProtection::Plain),
        Err(SpotWireError::UnsupportedSuite(1))
    ));
    let mut chunk = extract_vbsp_chunk(refs[0]).unwrap();
    *chunk.last_mut().unwrap() ^= 1;
    let clean_cover = render_default_cover(&["META"]).unwrap();
    let changed = inject_vbsp_chunk(&clean_cover, &chunk).unwrap();
    assert!(matches!(
        decode(&[&changed], SpotProtection::Plain),
        Err(SpotWireError::AuthenticationFailed)
    ));
}

use std::sync::Arc;
use vibe_registry::spot::{
    accounts::{AccountManager, LoginPrompt, SpotAccountError},
    manager::{add_plain_spot_repo_by_link, create_plain_spot_repo},
    peers::{JoinConsentPrompt, SpotPeerError},
    publish::{CreateRepoRequest, PublishPackageRequest, create_spot_repo, publish_package},
    transport::{MockTelegramServer, PeerKind, TelegramError, TelegramTransport},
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
fn spot_plain_two_accounts_resolve_all_links_and_refuse_encrypted_enrollment() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let pkg = tempfile::tempdir().unwrap();
    let author = AccountManager::from_settings_dir(a.path()).with_keyring(std::sync::Arc::new(
        vibe_registry::spot::accounts::FileMockOsKeyring::new(a.path().join("test-keyring.json")),
    ));
    let reader = AccountManager::from_settings_dir(b.path()).with_keyring(std::sync::Arc::new(
        vibe_registry::spot::accounts::FileMockOsKeyring::new(b.path().join("test-keyring.json")),
    ));
    let transport = Arc::new(MockTelegramServer::new());
    for (id, phone) in [("author", "+501"), ("reader", "+502")] {
        transport.add_user(id, phone, id, "111", None).unwrap();
    }
    let author_login = author
        .login_interactive(None, &mut Prompt("+501"), transport.as_ref())
        .unwrap();
    let reader_login = reader
        .login_interactive(None, &mut Prompt("+502"), transport.as_ref())
        .unwrap();
    let request = |name: &str, kind| CreateRepoRequest {
        data_endpoint: None,
        alias: name.into(),
        kind,
        title: name.into(),
        initial_about: String::new(),
        op_id: None,
        repo_id: None,
        export_access_to: None,
    };
    let add = |name: &str, url: &str| {
        add_plain_spot_repo_by_link(
            &reader,
            &b.path().join("registry.toml"),
            name,
            url,
            None,
            true,
            &mut Prompt("+502"),
            &mut Prompt("+502"),
            false,
            transport.as_ref(),
        )
        .map_err(|e| e.to_string())
    };
    for (alias, kind) in [
        ("private", PeerKind::PrivateChannel),
        ("public", PeerKind::PublicChannel),
    ] {
        let created = create_plain_spot_repo(
            &author,
            &a.path().join("registry.toml"),
            &request(alias, kind),
            None,
            true,
            &mut Prompt("+501"),
            false,
            transport.as_ref(),
        )
        .unwrap();
        std::fs::write(pkg.path().join("vibe.toml"),format!("[package]\ngroup='org.demo'\nname='{alias}'\nversion='1.0.0'\nkind='flow'\ndescription='demo'\n")).unwrap();
        let published = publish_package(
            &author_login,
            author.layout(),
            SpotProtection::Plain,
            &PublishPackageRequest {
                torrent: None,
                filename: None,
                new_meta: false,
                zip: false,
                repo_id: created.repo_id.clone(),
                peer_id: created.peer.id.clone(),
                package_dir: pkg.path().into(),
                custom_cover_png: None,
                description: None,
                max_chunk_plaintext: 1000,
                op_id: None,
                replace: false,
                delete_old: false,
                presentation_only_update: false,
            },
            false,
            transport.as_ref(),
        )
        .unwrap();
        let resolve = |entry| {
            let r = vibe_registry::MultiRegistryResolver::from_manifest(
                &[entry],
                &[],
                &[],
                b.path().join("registries"),
                Arc::new(vibe_registry::ShellGit::new()),
                3600,
            )
            .unwrap()
            .with_spot_settings_dir(b.path().into())
            .with_spot_transport(transport.clone());
            let found = r
                .resolve(&vibe_core::PackageRef::parse(&format!("org.demo/{alias}")).unwrap())
                .unwrap();
            let fetched = r.fetch(&found, &b.path().join("store")).unwrap();
            assert_eq!(
                fetched.content_hash,
                format!("sha256:{}", published.content_sha256)
            );
            assert_eq!(
                fetched.source_uri,
                format!("spot://telegram/{}", created.repo_id)
            );
        };
        // Creation cached only checksummed plain META. An encrypted offline open must not reuse it.
        let no_upgrade = vibe_registry::spot::peers::resolve_head(
            &author_login,
            &created.peer.id,
            &created.repo_id,
            &SpotKey::from_bytes([9; 32]),
            Some(author.layout()),
            None,
            true,
            transport.as_ref(),
        );
        assert!(matches!(no_upgrade, Err(SpotPeerError::OfflineCacheMiss)));
        if let Some(user) = created.peer.username {
            resolve(add(alias, &format!("https://t.me/{user}")).unwrap());
        } else {
            let channel = created
                .peer
                .id
                .0
                .strip_prefix("peer_")
                .unwrap()
                .parse()
                .unwrap();
            assert_eq!(
                transport.resolve_channel_by_id(&reader_login.session, channel),
                Err(TelegramError::NotMember)
            );
            let invite = std::fs::read_to_string(
                a.path()
                    .join("tg/private/locators")
                    .join(alias)
                    .join(&created.repo_id),
            )
            .unwrap();
            resolve(add("from-invite", &invite).unwrap());
            assert_eq!(
                transport
                    .resolve_channel_by_id(&reader_login.session, channel)
                    .unwrap()
                    .id,
                created.peer.id
            );
            resolve(add("from-id", &format!("https://t.me/c/{channel}/11")).unwrap());
            assert!(
                !std::fs::read_to_string(b.path().join("registry.toml"))
                    .unwrap()
                    .contains(&invite)
            );
        }
    }
    assert!(
        !a.path().join("tg/private/keys").exists() && !b.path().join("tg/private/keys").exists()
    );
    let sealed = create_spot_repo(
        &author,
        &author_login,
        &request("sealed", PeerKind::PublicChannel),
        false,
        transport.as_ref(),
    )
    .unwrap();
    let err = add(
        "sealed",
        &format!("https://t.me/{}", sealed.peer.username.unwrap()),
    )
    .unwrap_err();
    assert!(err.to_string().contains("vibe tg spot import"));
}

#[test]
fn spot_plain_live_pointer_uses_only_bare_channel_identity() {
    use vibe_registry::spot::{
        peers::{SpotHeadPointer, parse_head_pointer},
        transport::{PeerId, PeerInfo},
    };
    let peer = PeerInfo {
        id: PeerId("tg_ch_123_876".into()),
        kind: PeerKind::PrivateChannel,
        title: "demo".into(),
        about: String::new(),
        username: None,
        about_limit: 255,
    };
    let p = SpotHeadPointer::for_peer(&peer, "meta", "aabbccdd11223344", 1, Some(33));
    let marker = p.format_marker();
    assert!(!marker.contains("876"));
    let reader = PeerId("tg_ch_123_321".into());
    assert!(parse_head_pointer(&marker, &reader).is_ok());
    assert!(parse_head_pointer(&marker, &PeerId("tg_ch_124_321".into())).is_err());
    let legacy = marker.replace("tg_channel_123", "tg_ch_123_876");
    assert!(parse_head_pointer(&legacy, &reader).is_ok());
}

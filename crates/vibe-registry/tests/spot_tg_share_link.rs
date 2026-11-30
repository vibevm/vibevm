//! Telegram message references must not change the meaning of ordinary package names or chat links.
use vibe_registry::spot::{peers::TelegramTarget, share_link::parse_telegram_message_link};

#[test]
fn spot_tg_share_canonicalizes_public_and_joined_topic_messages() {
    for raw in [
        "t.me/Team/42",
        "https://t.me/TEAM/7/42?single",
        "https://telegram.me/team/42?comment=17#selection",
        "telegram.me/team/42",
    ] {
        let link = parse_telegram_message_link(raw).unwrap();
        assert_eq!(link.target, TelegramTarget::PublicUsername("team".into()));
        assert_eq!(link.msg_id, 42);
        assert_eq!(link.canonical_url, "https://t.me/team/42");
    }
    for raw in [
        "t.me/c/123456/42",
        "https://telegram.me/c/123456/9/42?thread=9",
    ] {
        let link = parse_telegram_message_link(raw).unwrap();
        assert_eq!(link.target, TelegramTarget::PrivateChannelId(123456));
        assert_eq!(link.canonical_url, "https://t.me/c/123456/42");
    }
}
#[test]
fn spot_tg_share_rejects_non_message_and_ambiguous_authorities() {
    for raw in [
        "org.demo/package",
        "t.me/team",
        "t.me/+invite",
        "t.me/c/123",
        "http://t.me/team/42",
        "https://example.org/team/42",
        "https://user@t.me/team/42",
        "https://t.me:443/team/42",
        "https://t.me.example.org/team/42",
        "t.me/team/1/2/3",
        "t.me/team/../42",
        "t.me/team/%34%32",
        "t.me/team/not-a-number",
        "t.me/team/0",
        "t.me/c/-1/42",
        "t.me/team/18446744073709551616",
        "t.me/joinchat/123",
    ] {
        assert!(parse_telegram_message_link(raw).is_none(), "{raw}");
    }
}

use std::io::{Cursor, Write};
use vibe_registry::spot::{
    accounts::{AccountManager, LoginPrompt, SpotAccountError},
    share_link::fetch_package_from_message_link,
    transport::{MockTelegramServer, PeerId, PeerKind, TelegramTransport},
    wire::{
        CoverSpec, EncodeOptions, SpotDocumentKind, SpotKey, SpotProtection, encode_document_parts,
        extract_verified_zip_package, pack_package_dir,
    },
};
const MANIFEST: &str = "[package]\ngroup='org.demo'\nname='linked'\nkind='flow'\nversion='1.0.0'\n";
fn zip_fixture(extra: Option<(&str, bool)>) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    zip.start_file("vibe.toml", options).unwrap();
    zip.write_all(MANIFEST.as_bytes()).unwrap();
    if let Some((name, symlink)) = extra {
        if symlink {
            zip.add_symlink(name, "vibe.toml", options).unwrap();
        } else {
            zip.start_file(name, options).unwrap();
            zip.write_all(b"fixture").unwrap();
        }
    }
    zip.finish().unwrap().into_inner()
}
#[test]
fn spot_tg_share_zip_rejects_parent_paths_and_links() {
    for extra in [
        ("../outside", false),
        ("/absolute", false),
        ("reference", true),
    ] {
        assert!(extract_verified_zip_package(&zip_fixture(Some(extra))).is_err());
    }
}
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
fn spot_tg_share_archives_multipart_keys_and_refusals() {
    let settings = tempfile::tempdir().unwrap();
    let pkg = tempfile::tempdir().unwrap();
    std::fs::write(pkg.path().join("vibe.toml"), MANIFEST).unwrap();
    let (tar, hash) = pack_package_dir(pkg.path()).unwrap();
    let server = MockTelegramServer::new();
    server.add_user("u", "+501", "U", "111", None).unwrap();
    let mgr = AccountManager::from_settings_dir(settings.path()).with_keyring(std::sync::Arc::new(
        vibe_registry::spot::accounts::FileMockOsKeyring::new(
            settings.path().join("test-keyring.json"),
        ),
    ));
    let acct = mgr.login_interactive(None, &mut Prompt, &server).unwrap();
    let public = PeerId("peer_11".into());
    let private = PeerId("peer_12".into());
    let invite = server
        .seed_peer(
            public.clone(),
            PeerKind::PublicChannel,
            "pkgs",
            "",
            Some("pkgs".into()),
            "u",
            true,
        )
        .unwrap();
    server
        .seed_peer(
            private.clone(),
            PeerKind::PrivateChannel,
            "private",
            "",
            None,
            "u",
            true,
        )
        .unwrap();
    let post = |id: &PeerId, data: &[u8]| {
        server
            .send_document(
                &acct.session,
                id,
                "pkg",
                "application/octet-stream",
                data,
                "",
            )
            .unwrap()
            .local_msg_id
    };
    let get = |username: &str, mid: u64, access: Option<&std::path::Path>| {
        let link = parse_telegram_message_link(&format!("https://t.me/{username}/{mid}")).unwrap();
        fetch_package_from_message_link(&link, settings.path(), None, access, false, &server)
            .map_err(|e| e.to_string())
    };
    for (id, user) in [(&public, "pkgs"), (&private, "c/12")] {
        for bytes in [&tar, &zip_fixture(None)] {
            assert_eq!(
                get(user, post(id, bytes), None)
                    .unwrap()
                    .stage
                    .content_sha256(),
                hash
            );
        }
    }
    let secret = "REREREREREREREREREREREREREREREREREREREREREQ=";
    let key = SpotKey::from_bytes([68; 32]);
    let access = pkg.path().join("key.json");
    std::fs::write(&access,serde_json::to_vec(&serde_json::json!({"schema":1,"protocol":"vibe-spot-access/1","repo_id":"repo","registry":{"type":"telegram","url":"https://t.me/pkgs"},"key_b64":secret})).unwrap()).unwrap();
    let mut last = 0;
    for mode in [SpotProtection::Plain, SpotProtection::Encrypted(key)] {
        for size in [10000, 64] {
            let (parts, _) = encode_document_parts(
                &EncodeOptions {
                    repo_id: "repo".into(),
                    pub_id: format!(
                        "p-{size}-{}",
                        if matches!(mode, SpotProtection::Plain) {
                            0
                        } else {
                            1
                        }
                    ),
                    kind: SpotDocumentKind::Package,
                    max_chunk_plaintext: size,
                    cover: CoverSpec::Meta,
                },
                &mode,
                &tar,
            )
            .unwrap();
            if size == 10000 && matches!(mode, SpotProtection::Encrypted(_)) {
                let forwarded = post(&private, &parts[0]);
                let error = get("c/12", forwarded, Some(&access)).err().unwrap();
                assert!(error.contains("not bound to this Telegram chat"));
            }
            for part in parts {
                last = post(&public, &part);
                server.send_text(&acct.session, &public, "between").unwrap();
            }
            if matches!(mode, SpotProtection::Plain) {
                assert_eq!(
                    get("pkgs", last, None).unwrap().stage.content_sha256(),
                    hash
                );
            } else {
                let msg = get("pkgs", last, None).err().unwrap();
                assert!(msg.contains("--access-file") && msg.contains("repo_id = repo"));
                assert_eq!(
                    get("pkgs", last, Some(&access))
                        .unwrap()
                        .stage
                        .content_sha256(),
                    hash
                );
            }
        }
    }
    mgr.store_repo_key(
        "repo",
        vibe_core::spot::SpotSecret(secret.into()),
        Some(vibe_core::spot::SpotSecret(format!(
            "https://t.me/+{invite}"
        ))),
    )
    .unwrap();
    assert_eq!(
        get("pkgs", last, None).unwrap().stage.content_sha256(),
        hash
    );
    let (meta, _) = encode_document_parts(
        &EncodeOptions {
            repo_id: "repo".into(),
            pub_id: "meta".into(),
            kind: SpotDocumentKind::Meta,
            max_chunk_plaintext: 100,
            cover: CoverSpec::Meta,
        },
        SpotProtection::Plain,
        b"metadata",
    )
    .unwrap();
    assert!(
        get("pkgs", post(&public, &meta[0]), None)
            .err()
            .unwrap()
            .contains("META")
    );
    assert!(get("pkgs", post(&public, b"not a package"), None).is_err());
    let text = server
        .send_text(&acct.session, &public, "no attachment")
        .unwrap();
    assert!(
        get("pkgs", text.local_msg_id, None)
            .err()
            .unwrap()
            .contains("no attached document")
    );
}

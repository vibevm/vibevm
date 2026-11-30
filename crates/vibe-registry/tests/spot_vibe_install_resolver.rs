//! Integration tests for `SPOT14-CATALOG` / S14 (`PROP-086#SPOT-RESOLVE`,
//! `PROP-087#WIRE-PACKAGE`).

use std::sync::Arc;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use tempfile::TempDir;
use vibe_core::spot::{SpotAccessFile, SpotEndpointDecl, SpotSecret, SpotTransportKind};
use vibe_registry::spot::accounts::{AccountManager, LoginPrompt, SpotAccountError};
use vibe_registry::spot::peers::{SpotHeadPointer, splice_head_pointer};
use vibe_registry::spot::transport::{MockTelegramServer, PeerId, PeerKind, TelegramTransport};
use vibe_registry::spot::wire::{
    CoverSpec, EncodeOptions, SpotDocumentKind, SpotEntryKind, SpotKey, SpotMetaEntry,
    SpotMetaSnapshot, encode_document_parts, pack_package_dir,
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
fn spot_resolve_fetch_and_replay_at_held_repository() {
    use vibe_core::{
        PackageRef,
        manifest::{LockedPackage, RegistrySection},
    };
    use vibe_registry::{MultiRegistryResolver, ShellGit};
    let home = TempDir::new().unwrap();
    let scratch = TempDir::new().unwrap();
    let server = Arc::new(MockTelegramServer::new());
    server
        .add_user("author", "+501", "Author", "111", None)
        .unwrap();
    let mgr = AccountManager::from_settings_dir(home.path()).with_keyring(std::sync::Arc::new(
        vibe_registry::spot::accounts::FileMockOsKeyring::new(
            home.path().join("test-keyring.json"),
        ),
    ));
    let account = mgr
        .login_interactive(None, &mut FixedLogin("+501", "111"), server.as_ref())
        .unwrap();
    let peer_id = PeerId("test-peer".into());
    let invite = server
        .seed_peer(
            peer_id.clone(),
            PeerKind::PrivateChannel,
            "Spot",
            "",
            None,
            "author",
            true,
        )
        .unwrap();
    let peer = server.get_peer_info(&account.session, &peer_id).unwrap();
    let repo_id = "install-test";
    let key_bytes = [0x44; 32];
    let key = SpotKey::from_bytes(key_bytes);
    let mut snap = SpotMetaSnapshot::empty(repo_id);
    snap.generation = 1;
    snap.predecessor_doc_sha256 = Some("0".repeat(64));
    for version in ["1.0.0", "1.0.1"] {
        let (archive, content_sha256) = build_pkg("demo", version);
        let pub_id = format!("release-{}", version.replace('.', "-"));
        let (png, doc_sha256) = encode_document_parts(
            &EncodeOptions {
                repo_id: repo_id.into(),
                pub_id: pub_id.clone(),
                kind: SpotDocumentKind::Package,
                max_chunk_plaintext: 1024 * 1024,
                cover: CoverSpec::Package {
                    name: "org.demo/demo".into(),
                    version: version.into(),
                },
            },
            &key,
            &archive,
        )
        .unwrap();
        let message = server
            .send_document(
                &account.session,
                &peer_id,
                "demo.png",
                "image/png",
                &png[0],
                "spot:package",
            )
            .unwrap();
        snap.entries.push(SpotMetaEntry {
            group: "org.demo".into(),
            name: "demo".into(),
            version: version.into(),
            pub_id,
            kind: SpotEntryKind::Package,
            content_sha256,
            doc_sha256,
            part_count: 1,
            part_locators: vec![format!("msg:{}", message.local_msg_id)],
            description: None,
        });
    }
    let (png, digest) = encode_document_parts(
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
    let m = server
        .send_document(
            &account.session,
            &peer_id,
            "meta.png",
            "image/png",
            &png[0],
            "spot:meta",
        )
        .unwrap();
    let pointer = SpotHeadPointer::for_peer(&peer, "meta-1", &digest, 1, Some(m.local_msg_id));
    server
        .edit_peer_about(
            &account.session,
            &peer_id,
            &splice_head_pointer("", &pointer, peer.about_limit).unwrap(),
        )
        .unwrap();
    let invite_url = format!("https://t.me/+{invite}");
    let access_file = scratch.path().join("access.json");
    mgr.export_access_file(
        &SpotAccessFile {
            schema: 1,
            protocol: "vibe-spot-access/1".into(),
            repo_id: repo_id.into(),
            registry: SpotEndpointDecl {
                r#type: Some(SpotTransportKind::Telegram),
                url: Some(invite_url.clone()),
            },
            key_b64: SpotSecret(STANDARD.encode(key_bytes)),
            name: Some("demo".into()),
            data: None,
            invite: Some(SpotSecret(invite_url.clone())),
            depth: Some(0),
            required_features: vec![],
        },
        &access_file,
    )
    .unwrap();
    let row = mgr
        .import_access_file(&access_file, "demo")
        .unwrap()
        .registry_entry;
    let store = scratch.path().join("store");
    let make = |rows: &[RegistrySection]| {
        MultiRegistryResolver::from_manifest(
            rows,
            &[],
            &[],
            scratch.path().join("cache"),
            Arc::new(ShellGit::new()),
            3600,
        )
        .unwrap()
        .with_spot_settings_dir(home.path().into())
        .with_spot_transport(server.clone())
        .with_store_root(store.clone())
    };
    let before = server.recorded_calls().unwrap().len();
    let local_root = scratch.path().join("local");
    let local_pkg = local_root.join("org.demo/near/v1.0.0");
    std::fs::create_dir_all(&local_pkg).unwrap();
    std::fs::write(
        local_pkg.join("vibe.toml"),
        "[package]\ngroup='org.demo'\nname='near'\nversion='1.0.0'\nkind='flow'\n",
    )
    .unwrap();
    let local: RegistrySection = toml::from_str(&format!(
        "name='near'\nurl='file://{}'",
        local_root.display()
    ))
    .unwrap();
    let r = make(&[local, row.clone()]);
    assert_eq!(r.sources().unwrap().len(), 2);
    r.resolve(&PackageRef::parse("org.demo/near").unwrap())
        .unwrap();
    assert_eq!(server.recorded_calls().unwrap().len(), before);
    let old = PackageRef::parse("org.demo/demo@=1.0.0").unwrap();
    let latest = PackageRef::parse("org.demo/demo").unwrap();
    let got = r.fetch(&r.resolve(&old).unwrap(), &store).unwrap();
    assert_eq!(
        got.content_hash,
        format!("sha256:{}", snap.entries[0].content_sha256)
    );
    assert_eq!(got.source_uri, "spot://telegram/install-test");
    assert!(got.source_ref.is_none() && got.resolved_commit.is_none());
    let held:LockedPackage=toml::from_str(&format!("group='org.demo'\nname='demo'\nversion='1.0.0'\nkind='flow'\nregistry='demo'\nsource_kind='registry'\nsource_url='{}'\ncontent_hash='{}'",got.source_uri,got.content_hash)).unwrap();
    let lock_text = toml::to_string(&held).unwrap();
    for secret in [&invite_url, &STANDARD.encode(key_bytes), &account.session.0] {
        assert!(!lock_text.contains(secret));
    }
    assert!(!lock_text.contains("msg:"));
    let legacy: LockedPackage =
        toml::from_str(&lock_text.replace("spot://telegram/", "spot-ref://telegram/")).unwrap();
    let legacy_reg: RegistrySection = toml::from_str(
        &toml::to_string(&row)
            .unwrap()
            .replace("spot://telegram/", "spot-ref://telegram/"),
    )
    .unwrap();
    let replay = make(&[])
        .with_locked_packages(vec![legacy.clone()])
        .with_offline(true);
    assert_eq!(
        replay
            .fetch(&replay.resolve(&old).unwrap(), &store)
            .unwrap()
            .content_hash,
        got.content_hash
    );
    let legacy_update = make(&[legacy_reg])
        .with_locked_packages(vec![legacy])
        .with_locked_updates();
    assert_eq!(
        legacy_update
            .resolve(&latest)
            .unwrap()
            .resolved
            .version
            .to_string(),
        "1.0.1"
    );
    let mut disabled = row.clone();
    disabled.enabled = false;
    let before = server.recorded_calls().unwrap().len();
    for rows in [vec![], vec![disabled]] {
        let replay = make(&rows)
            .with_locked_packages(vec![held.clone()])
            .with_offline(true);
        let res = replay.resolve(&old).unwrap();
        assert!(res.from_store);
        assert_eq!(
            replay.fetch(&res, &store).unwrap().content_hash,
            got.content_hash
        );
        let missing = make(&rows)
            .with_store_root(scratch.path().join("empty-store"))
            .with_locked_packages(vec![held.clone()]);
        let err = missing.resolve(&old).err().unwrap().to_string();
        assert!(err.contains("not configured or is disabled"), "{err}");
        let update = make(&rows)
            .with_locked_packages(vec![held.clone()])
            .with_locked_updates();
        let error = update.resolve(&latest).err().unwrap().to_string();
        for hint in [
            "not configured or is disabled",
            "org.demo/demo",
            "spot://telegram/install-test",
            "registry.toml",
            "SPOT-RESOLVE",
        ] {
            assert!(error.contains(hint), "{error}");
        }
    }
    assert_eq!(before, server.recorded_calls().unwrap().len());
    let updated = make(std::slice::from_ref(&row))
        .with_locked_packages(vec![held.clone()])
        .with_locked_updates();
    let newer = updated.resolve(&latest).unwrap();
    assert_eq!(newer.resolved.version.to_string(), "1.0.1");
    assert!(newer.source_ref.is_none());
    assert_eq!(
        updated.fetch(&newer, &store).unwrap().content_hash,
        format!("sha256:{}", snap.entries[1].content_sha256)
    );
    // Republish the same coordinate with different, independently verified content.
    let replacement = TempDir::new().unwrap();
    std::fs::write(
        replacement.path().join("vibe.toml"),
        "[package]\ngroup='org.demo'\nname='demo'\nversion='1.0.0'\nkind='flow'\n",
    )
    .unwrap();
    std::fs::write(replacement.path().join("payload"), "new bytes").unwrap();
    let (archive, new_hash) = pack_package_dir(replacement.path()).unwrap();
    let (parts, doc_hash) = encode_document_parts(
        &EncodeOptions {
            repo_id: repo_id.into(),
            pub_id: "replacement".into(),
            kind: SpotDocumentKind::Package,
            max_chunk_plaintext: 1024 * 1024,
            cover: CoverSpec::Package {
                name: "org.demo/demo".into(),
                version: "1.0.0".into(),
            },
        },
        &key,
        &archive,
    )
    .unwrap();
    let msg = server
        .send_document(
            &account.session,
            &peer_id,
            "replacement.png",
            "image/png",
            &parts[0],
            "spot:package",
        )
        .unwrap();
    snap.entries[0].content_sha256 = new_hash.clone();
    snap.entries[0].doc_sha256 = doc_hash;
    snap.entries[0].pub_id = "replacement".into();
    snap.entries[0].part_locators = vec![format!("msg:{}", msg.local_msg_id)];
    snap.generation = 2;
    snap.predecessor_doc_sha256 = Some(digest.clone());
    let (parts, meta_hash) = encode_document_parts(
        &EncodeOptions {
            repo_id: repo_id.into(),
            pub_id: "meta-2".into(),
            kind: SpotDocumentKind::Meta,
            max_chunk_plaintext: 1024 * 1024,
            cover: CoverSpec::Meta,
        },
        &key,
        &snap.to_json_bytes().unwrap(),
    )
    .unwrap();
    let msg = server
        .send_document(
            &account.session,
            &peer_id,
            "meta2.png",
            "image/png",
            &parts[0],
            "spot:meta",
        )
        .unwrap();
    let pointer = SpotHeadPointer::for_peer(&peer, "meta-2", &meta_hash, 1, Some(msg.local_msg_id));
    server
        .edit_peer_about(
            &account.session,
            &peer_id,
            &splice_head_pointer("", &pointer, peer.about_limit).unwrap(),
        )
        .unwrap();
    let refresh = make(&[row]);
    let (_, inspected) = refresh
        .inspect_upstream_version_and_hash(
            &old,
            Some(("spot://telegram/install-test", Some("demo"))),
        )
        .unwrap();
    assert_eq!(inspected, Some(format!("sha256:{new_hash}")));
    assert!(
        refresh
            .fetch_spot_update_with_refresh(
                &old,
                "spot://telegram/install-test",
                Some("demo"),
                &store,
                false
            )
            .is_err()
    );
    assert_eq!(
        std::fs::read_to_string(got.cache_dir.join("vibevm/vibespecs/README.md")).unwrap(),
        "# demo 1.0.0\n"
    );
    let fresh = refresh
        .fetch_spot_update_with_refresh(
            &old,
            "spot://telegram/install-test",
            Some("demo"),
            &store,
            true,
        )
        .unwrap();
    assert_eq!(fresh.content_hash, format!("sha256:{new_hash}"));
    assert_eq!(
        std::fs::read_to_string(fresh.cache_dir.join("payload")).unwrap(),
        "new bytes"
    );
    std::fs::write(got.cache_dir.join("payload"), "tampered").unwrap();
    let replay = make(&[])
        .with_locked_packages(vec![held])
        .with_offline(true);
    assert!(
        replay
            .fetch(&replay.resolve(&old).unwrap(), &store)
            .is_err()
    );
}

//! Recovery contracts use only the persistent file-backed Telegram mock.
#[path = "preflight_tests.rs"]
mod preflight_tests;
use super::*;
use crate::spot::{
    accounts::{LoginPrompt, SpotAccountError},
    catalog::materialize_verified_package,
    transport::{FileMockTelegramTransport, MockState, PeerRights},
};
use std::sync::Arc;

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
struct Fixture {
    home: tempfile::TempDir,
    transport: Arc<FileMockTelegramTransport>,
    accounts: AccountManager,
    a: PinnedAccount,
    b: PinnedAccount,
    c: PinnedAccount,
    source: publish::CreateRepoReport,
    key: SpotProtection,
    _packages: Vec<tempfile::TempDir>,
}
impl Fixture {
    fn new(mode: RestoreMode) -> Self {
        let home = tempfile::tempdir().unwrap();
        let transport = Arc::new(FileMockTelegramTransport::new(
            home.path().join("telegram.json"),
        ));
        let mut state = MockState::new();
        for (id, phone) in [("a", "+701"), ("b", "+702"), ("c", "+703")] {
            state.add_user(id, phone, id, "111", None);
        }
        transport.init_state(&state).unwrap();
        let accounts = AccountManager::for_transport(home.path(), transport.as_ref());
        let a = accounts
            .login_interactive(Some("account-a"), &mut Prompt("+701"), transport.as_ref())
            .unwrap();
        let b = accounts
            .login_interactive(Some("account-b"), &mut Prompt("+702"), transport.as_ref())
            .unwrap();
        let c = accounts
            .login_interactive(Some("account-c"), &mut Prompt("+703"), transport.as_ref())
            .unwrap();
        let req = CreateRepoRequest {
            data_endpoint: None,
            alias: "source".into(),
            kind: PeerKind::PrivateChannel,
            title: "Original".into(),
            initial_about: "source only".into(),
            repo_id: None,
            op_id: None,
            export_access_to: None,
        };
        let mut source = if mode == RestoreMode::Encrypted {
            publish::create_spot_repo(&accounts, &a, &req, false, transport.as_ref()).unwrap()
        } else {
            req.create_plain(
                &accounts,
                &a,
                mode == RestoreMode::Raw,
                false,
                transport.as_ref(),
            )
            .unwrap()
        };
        source.registry_entry.spot.as_mut().unwrap().account = Some("account-a".into());
        save_new_spot_entry(
            &home.path().join("registry.toml"),
            source.registry_entry.clone(),
        )
        .unwrap();
        let key = if mode == RestoreMode::Encrypted {
            let rec = accounts.load_repo_key(&source.key_ref).unwrap();
            SpotProtection::Encrypted(SpotKey::from_base64(&rec.key_b64.0).unwrap())
        } else if mode == RestoreMode::Raw {
            SpotProtection::Raw
        } else {
            SpotProtection::Plain
        };
        let packages: Vec<_> = ["one", "two", "three"].into_iter().map(|name| {
            let dir = tempfile::tempdir().unwrap();
            std::fs::write(dir.path().join("vibe.toml"), format!("[package]\ngroup='org.demo'\nname='{name}'\nversion='1.0.0'\nkind='flow'\ndescription='recovery fixture'\n")).unwrap();
            std::fs::write(dir.path().join("payload.txt"), name).unwrap();
            dir
        }).collect();
        let cover = home.path().join("cover.png");
        std::fs::write(
            &cover,
            wire::render_default_cover(&["Recovery fixture"]).unwrap(),
        )
        .unwrap();
        let outcome = publish::publish_batch(
            &a,
            accounts.layout(),
            &key,
            &BatchPublishRequest {
                repo_id: source.repo_id.clone(),
                peer_id: source.peer.id.clone(),
                items: packages
                    .iter()
                    .map(|p| BatchPublishItem {
                        package_dir: p.path().into(),
                        filename: None,
                        custom_cover_png: Some(cover.clone()),
                        description: Some("preserved description".into()),
                        entities: Vec::new(),
                        replace: false,
                        delete_old: false,
                        zip: false,
                    })
                    .collect(),
                new_meta: false,
                delay_min_ms: 0,
                delay_max_ms: 0,
                max_chunk_plaintext: 1024 * 1024,
            },
            false,
            transport.as_ref(),
        )
        .unwrap();
        assert_eq!(outcome.succeeded.len(), 3);
        Self {
            home,
            transport,
            accounts,
            a,
            b,
            c,
            source,
            key,
            _packages: packages,
        }
    }
    fn warm(&self) {
        let client = SpotCatalogClient::open(
            &self.source.registry_entry,
            self.home.path(),
            self.transport.clone(),
            false,
            Some(self.source.peer.id.clone()),
        )
        .unwrap();
        let report = warm_spot_cache(self.home.path(), &client).unwrap();
        assert_eq!(report.cached_packages, 3);
        assert_eq!(report.cached_covers, 3);
    }
    fn request(&self, mode: RestoreMode) -> RestoreRequest {
        RestoreRequest {
            source_cache_id: "source".into(),
            new_alias: "recovered".into(),
            new_title: "Recovered title".into(),
            target_account: "account-b".into(),
            mode,
            chat_kind: PeerKind::PrivateChannel,
            handle: None,
            about: "fresh about".into(),
            export_access_path: (mode == RestoreMode::Encrypted)
                .then(|| self.home.path().join("fresh-access.json")),
            delay_min_ms: 0,
            delay_max_ms: 0,
            allow_partial: false,
        }
    }
    fn clear_calls(&self) {
        self.transport.with_state(|s| s.clear_calls()).unwrap();
    }
    fn assert_no_remote_writes(&self) {
        self.transport
            .with_state(|s| {
                assert!(!s.recorded_calls().iter().any(|c| matches!(
                    c.op.as_str(),
                    "create_peer" | "send_document" | "edit_peer_about" | "set_channel_username"
                )))
            })
            .unwrap();
    }
}

#[test]
fn lost_a_warmed_three_packages_restore_to_b_install_as_c_all_modes() {
    for mode in [RestoreMode::Plain, RestoreMode::Encrypted, RestoreMode::Raw] {
        let f = Fixture::new(mode);
        f.warm();
        let original_key = (mode == RestoreMode::Encrypted).then(|| {
            f.accounts
                .load_repo_key(&f.source.key_ref)
                .unwrap()
                .key_b64
                .0
        });
        // Lose the source session/profile/cache and key. Mirror data survives independently.
        f.accounts
            .forget_local("account-a", Some("account-b"), &[])
            .unwrap();
        if mode == RestoreMode::Encrypted {
            f.accounts
                .layout()
                .delete_key_record(&f.source.key_ref)
                .unwrap();
        }
        f.clear_calls();
        let req = f.request(mode);
        let result = restore_repo_from_cache(
            f.home.path(),
            &f.home.path().join("registry.toml"),
            &req,
            false,
            f.transport.as_ref(),
        )
        .unwrap();
        assert_eq!(result.restored_count, 3);
        assert_eq!(result.meta_generation, 1);
        assert_ne!(result.new_repo_id, f.source.repo_id);
        let cfg = GlobalRegistryConfig::load_from(&f.home.path().join("registry.toml")).unwrap();
        let mut reg = cfg
            .registries
            .into_iter()
            .find(|r| r.name == "recovered")
            .unwrap();
        assert_eq!(
            reg.spot.as_ref().unwrap().account.as_deref(),
            Some("account-b")
        );
        let b_client =
            SpotCatalogClient::open(&reg, f.home.path(), f.transport.clone(), false, None).unwrap();
        assert_eq!(b_client.peer.title, "Recovered title");
        if let Some(old) = original_key {
            let new = f
                .accounts
                .load_repo_key(reg.spot.as_ref().unwrap().key_ref.as_deref().unwrap())
                .unwrap();
            assert_ne!(new.key_b64.0, old);
            let access = std::fs::read_to_string(req.export_access_path.as_ref().unwrap()).unwrap();
            assert!(!access.contains(&old));
            assert!(!access.contains(&f.a.session.0));
        }
        f.transport
            .with_state(|s| {
                s.add_member_with_rights(&b_client.peer.id, &f.c.user_id, PeerRights::reader_only())
            })
            .unwrap();
        reg.spot.as_mut().unwrap().account = Some("account-c".into());
        let client = SpotCatalogClient::open(
            &reg,
            f.home.path(),
            f.transport.clone(),
            false,
            Some(b_client.peer.id.clone()),
        )
        .unwrap();
        for name in ["one", "two", "three"] {
            let fetched = client
                .fetch_package_default("org.demo", name, "1.0.0", None)
                .unwrap();
            assert_eq!(
                fetched.entry.description.as_deref(),
                Some("preserved description")
            );
            let dest = tempfile::tempdir().unwrap();
            materialize_verified_package(&fetched, dest.path()).unwrap();
            assert_eq!(
                std::fs::read_to_string(dest.path().join("payload.txt")).unwrap(),
                name
            );
        }
        assert_ne!(f.b.account_id, f.c.account_id);
    }
}

#[test]
fn same_account_clone_allowed_but_alias_collision_rejected_before_writes() {
    let f = Fixture::new(RestoreMode::Plain);
    f.warm();
    let mut req = f.request(RestoreMode::Encrypted);
    req.target_account = "account-a".into();
    let report = restore_repo_from_cache(
        f.home.path(),
        &f.home.path().join("registry.toml"),
        &req,
        false,
        f.transport.as_ref(),
    )
    .unwrap();
    assert_eq!(report.restored_count, 3);
    f.clear_calls();
    assert!(
        restore_repo_from_cache(
            f.home.path(),
            &f.home.path().join("registry.toml"),
            &req,
            false,
            f.transport.as_ref()
        )
        .is_err()
    );
    f.assert_no_remote_writes();
}

#[test]
fn corrupted_archive_and_wrong_canonical_hash_fail_before_creation_even_partial() {
    let f = Fixture::new(RestoreMode::Plain);
    f.warm();
    let snapshot = cache_ops::load_mirror_snapshot(f.home.path(), "source").unwrap();
    let digest = &snapshot.entries[0].content_sha256;
    let path = f
        .home
        .path()
        .join("tg/cache/mirrors/blobs")
        .join(format!("{digest}.tar.gz"));
    std::fs::write(&path, b"corrupt").unwrap();
    f.clear_calls();
    let mut req = f.request(RestoreMode::Plain);
    req.allow_partial = true;
    assert!(
        restore_repo_from_cache(
            f.home.path(),
            &f.home.path().join("registry.toml"),
            &req,
            false,
            f.transport.as_ref()
        )
        .is_err()
    );
    f.assert_no_remote_writes();
    // Canonical mismatch is not interchangeable with compressed-byte SHA-256.
    let (archive, canonical) = wire::pack_package_dir(f._packages[1].path()).unwrap();
    assert_ne!(wire::raw::digest(&archive), canonical);
    assert!(wire::extract_verified_package(&archive, None, None, None, Some(digest)).is_err());
}

#[test]
fn impossible_batch_or_delay_rejected_before_creating_peer() {
    let f = Fixture::new(RestoreMode::Plain);
    f.warm();
    let mut req = f.request(RestoreMode::Plain);
    req.delay_max_ms = 35_000;
    f.clear_calls();
    assert!(
        restore_repo_from_cache(
            f.home.path(),
            &f.home.path().join("registry.toml"),
            &req,
            false,
            f.transport.as_ref()
        )
        .is_err()
    );
    f.assert_no_remote_writes();
    assert!(!f.key.is_raw());
}

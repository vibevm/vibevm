//! Real archive/batch contracts with in-memory and persisted Telegram mocks.
use super::*;
use crate::spot::{
    accounts::{AccountManager, LoginPrompt, SpotAccountError},
    cache_ops,
    publish::{CreateRepoRequest, publish_batch},
    transport::{FileMockTelegramTransport, MockTelegramServer, PeerKind},
};
use std::sync::Arc;

struct Prompt(&'static str);
impl LoginPrompt for Prompt {
    fn prompt_phone(&mut self) -> std::result::Result<Option<String>, SpotAccountError> {
        Ok(Some(self.0.into()))
    }
    fn prompt_code(&mut self) -> std::result::Result<Option<String>, SpotAccountError> {
        Ok(Some("111".into()))
    }
    fn prompt_2fa_password(&mut self) -> std::result::Result<Option<String>, SpotAccountError> {
        Ok(None)
    }
}
struct Fixture {
    home: tempfile::TempDir,
    local: tempfile::TempDir,
    source: SpotCatalogClient,
    target: SpotCatalogClient,
    transport: Arc<dyn TelegramTransport>,
    file: Option<FileMockTelegramTransport>,
}
impl Fixture {
    fn new(file: bool) -> Self {
        let home = tempfile::tempdir().unwrap();
        let local = tempfile::tempdir().unwrap();
        let server = MockTelegramServer::new();
        server
            .add_user("author", "+701", "Author", "111", None)
            .unwrap();
        server
            .add_user("target-author", "+702", "Target", "111", None)
            .unwrap();
        let persisted = file.then(|| FileMockTelegramTransport::new(home.path().join("mock.json")));
        let transport: Arc<dyn TelegramTransport> = if file {
            let transport = FileMockTelegramTransport::new(home.path().join("mock.json"));
            transport
                .init_state(&server.with_state(|s| s.clone()).unwrap())
                .unwrap();
            Arc::new(transport)
        } else {
            Arc::new(server)
        };
        let accounts = AccountManager::for_transport(home.path(), transport.as_ref());
        let account = accounts
            .login_interactive(
                Some("source-account"),
                &mut Prompt("+701"),
                transport.as_ref(),
            )
            .unwrap();
        let target_account = accounts
            .login_interactive(
                Some("target-account"),
                &mut Prompt("+702"),
                transport.as_ref(),
            )
            .unwrap();
        let create = |alias: &str| CreateRepoRequest {
            data_endpoint: None,
            alias: alias.into(),
            title: alias.into(),
            kind: PeerKind::PrivateChannel,
            initial_about: String::new(),
            repo_id: None,
            op_id: None,
            export_access_to: None,
        };
        let mut source = create("source")
            .create_plain(&accounts, &account, false, false, transport.as_ref())
            .unwrap();
        let mut target = publish::create_spot_repo(
            &accounts,
            &target_account,
            &create("target"),
            false,
            transport.as_ref(),
        )
        .unwrap();
        source.registry_entry.spot.as_mut().unwrap().account = Some("source-account".into());
        target.registry_entry.spot.as_mut().unwrap().account = Some("target-account".into());
        let source = SpotCatalogClient::open(
            &source.registry_entry,
            home.path(),
            transport.clone(),
            false,
            Some(source.peer.id),
        )
        .unwrap();
        let target = SpotCatalogClient::open(
            &target.registry_entry,
            home.path(),
            transport.clone(),
            false,
            Some(target.peer.id),
        )
        .unwrap();
        let cover = local.path().join("cover.png");
        image::RgbaImage::from_pixel(32, 32, image::Rgba([29, 103, 191, 255]))
            .save(&cover)
            .unwrap();
        let mut items = Vec::new();
        for name in ["one", "two", "three", "four"] {
            let dir = local.path().join("org.demo").join(name).join("v1.0.0");
            std::fs::create_dir_all(dir.join("vibevm/vibespecs")).unwrap();
            std::fs::write(dir.join("vibe.toml"), format!("[package]\ngroup='org.demo'\nname='{name}'\nversion='1.0.0'\nkind='flow'\ndescription='original {name}'\n")).unwrap();
            std::fs::write(dir.join("vibevm/vibespecs/doc.md"), name).unwrap();
            items.push(BatchPublishItem {
                package_dir: dir,
                filename: None,
                custom_cover_png: Some(cover.clone()),
                description: Some(format!("original {name}")),
                entities: Vec::new(),
                replace: false,
                delete_old: false,
                zip: false,
            });
        }
        publish_batch(
            &account,
            accounts.layout(),
            &source.key,
            &BatchPublishRequest {
                repo_id: source.repo_id.clone(),
                peer_id: source.peer.id.clone(),
                items,
                new_meta: false,
                delay_min_ms: 0,
                delay_max_ms: 0,
                max_chunk_plaintext: 1024 * 1024,
            },
            false,
            transport.as_ref(),
        )
        .unwrap();
        Self {
            home,
            local,
            source,
            target,
            transport,
            file: persisted,
        }
    }
    fn request(&self) -> CopyPackagesRequest {
        CopyPackagesRequest {
            coordinates: vec!["org.demo/one@1.0.0".into(), "org.demo/three@1.0.0".into()],
            replace: false,
            delete_old: false,
            new_meta: false,
            delay_min_ms: 0,
            delay_max_ms: 0,
        }
    }
    fn copy(
        &self,
        source: &CopySource<'_>,
        request: &CopyPackagesRequest,
    ) -> Result<CopyPackagesOutcome> {
        copy_packages_between_repos(
            self.home.path(),
            source,
            &self.target,
            request,
            false,
            self.transport.as_ref(),
        )
    }
}

#[test]
fn selected_spot_packages_reencode_into_encrypted_target_in_one_generation() {
    for file in [false, true] {
        let f = Fixture::new(file);
        assert_ne!(f.source.account.account_id, f.target.account.account_id);
        let source = f.source.resolve_head_fresh(None).unwrap();
        let before = f.target.resolve_head_fresh(None).unwrap();
        let outcome = f.copy(&CopySource::Spot(&f.source), &f.request()).unwrap();
        assert_eq!(outcome.copied.len(), 2);
        assert!(outcome.failed.is_empty());
        assert_eq!(outcome.meta_generation, before.snapshot.generation + 1);
        let target = f.target.resolve_head_fresh(None).unwrap();
        assert_eq!(target.snapshot.entries.len(), 2);
        for entry in &target.snapshot.entries {
            let original = source
                .snapshot
                .entries
                .iter()
                .find(|e| e.name == entry.name)
                .unwrap();
            assert_eq!(entry.content_sha256, original.content_sha256);
            assert_eq!(entry.description, original.description);
            assert_ne!(entry.pub_id, original.pub_id);
            assert_ne!(entry.doc_sha256, original.doc_sha256);
            let preview = f
                .target
                .load_package_cover_preview(entry, true, 4096, 4096)
                .unwrap()
                .unwrap();
            assert_eq!((preview.width, preview.height), (32, 32));
            assert!(
                preview
                    .pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .all(|p| *p == [29, 103, 191, 255])
            );
            f.target
                .fetch_package_default(&entry.group, &entry.name, &entry.version, None)
                .unwrap();
        }
        let repeated = f.copy(&CopySource::Spot(&f.source), &f.request()).unwrap();
        assert!(repeated.copied.is_empty());
        assert_eq!(repeated.skipped.len(), 2);
        assert_eq!(repeated.meta_generation, outcome.meta_generation);
    }
}

#[test]
fn local_layout_packages_are_verified_and_staged_before_publication() {
    let f = Fixture::new(true);
    let source = CopySource::Directory {
        label: "embedded",
        root: f.local.path(),
    };
    let prepared =
        prepare_copy_packages(f.home.path(), &source, &f.target, &f.request(), false).unwrap();
    std::fs::write(
        f.local
            .path()
            .join("org.demo/one/v1.0.0/vibevm/vibespecs/doc.md"),
        "late mutation",
    )
    .unwrap();
    let outcome = copy_prepared_packages(prepared, &f.target, false, f.transport.as_ref()).unwrap();
    assert_eq!(outcome.copied.len(), 2);
    assert_eq!(
        outcome.copied[0].content_sha256,
        f.source
            .resolve_head_fresh(None)
            .unwrap()
            .snapshot
            .entries
            .iter()
            .find(|e| e.name == "one")
            .unwrap()
            .content_sha256
    );
}

#[test]
fn missing_duplicate_same_peer_and_corrupt_cache_fail_before_target_mutation() {
    let f = Fixture::new(false);
    let before = f.target.resolve_head_fresh(None).unwrap();
    let mut request = f.request();
    request.coordinates.push("org.demo/missing@1.0.0".into());
    assert!(f.copy(&CopySource::Spot(&f.source), &request).is_err());
    request.coordinates = vec!["org.demo/one@1.0.0".into(); 2];
    assert!(f.copy(&CopySource::Spot(&f.source), &request).is_err());
    assert!(f.copy(&CopySource::Spot(&f.target), &f.request()).is_err());
    let mut alias = Fixture::new(false);
    alias.source.peer.id = alias.target.peer.id.clone();
    alias.source.registry_name = "different-alias".into();
    assert!(
        alias
            .copy(&CopySource::Spot(&alias.source), &alias.request())
            .is_err()
    );
    let head = f.source.resolve_head_fresh(None).unwrap();
    let entry = head
        .snapshot
        .entries
        .iter()
        .find(|e| e.name == "one")
        .unwrap();
    // Valid archive under the wrong canonical content identity must fail closed.
    let (wrong, _) = wire::pack_package_dir(&f.local.path().join("org.demo/two/v1.0.0")).unwrap();
    let (valid, _) = wire::pack_package_dir(&f.local.path().join("org.demo/one/v1.0.0")).unwrap();
    cache_ops::store_cached_archive(f.home.path(), &entry.content_sha256, &valid).unwrap();
    std::fs::write(
        f.home
            .path()
            .join("tg/cache/mirrors/blobs")
            .join(format!("{}.tar.gz", entry.content_sha256)),
        wrong,
    )
    .unwrap();
    assert!(f.copy(&CopySource::Spot(&f.source), &f.request()).is_err());
    assert_eq!(
        f.target.resolve_head_fresh(None).unwrap().snapshot,
        before.snapshot
    );
}

#[test]
fn changed_target_baseline_and_offline_are_rejected() {
    let f = Fixture::new(true);
    let prepared = prepare_copy_packages(
        f.home.path(),
        &CopySource::Spot(&f.source),
        &f.target,
        &f.request(),
        false,
    )
    .unwrap();
    f.copy(&CopySource::Spot(&f.source), &f.request()).unwrap();
    assert!(copy_prepared_packages(prepared, &f.target, false, f.transport.as_ref()).is_err());
    assert!(
        copy_packages_between_repos(
            f.home.path(),
            &CopySource::Spot(&f.source),
            &f.target,
            &f.request(),
            true,
            f.transport.as_ref()
        )
        .is_err()
    );
}

#[test]
fn verified_cache_avoids_payload_download_and_strips_source_cover_carrier() {
    let f = Fixture::new(true);
    let head = f.source.resolve_head_fresh(None).unwrap();
    for entry in head
        .snapshot
        .entries
        .iter()
        .filter(|e| ["one", "three"].contains(&e.name.as_str()))
    {
        let package = f
            .source
            .fetch_package_default(&entry.group, &entry.name, &entry.version, None)
            .unwrap();
        cache_ops::store_cached_archive(
            f.home.path(),
            &entry.content_sha256,
            &package.archive_bytes,
        )
        .unwrap();
        let id = entry.part_locators[0]
            .strip_prefix("msg:")
            .unwrap()
            .parse()
            .unwrap();
        let msg = f
            .transport
            .get_message_by_id(&f.source.account.session, &f.source.peer.id, id)
            .unwrap()
            .unwrap();
        let bytes = f
            .transport
            .download_document(
                &f.source.account.session,
                &f.source.peer.id,
                &msg.document.unwrap().doc_id,
            )
            .unwrap();
        // Legacy thumbnail caches may contain a full source carrier, not just pixels.
        cache_ops::store_cached_cover(f.home.path(), &entry.content_sha256, &bytes).unwrap();
    }
    let file = f.file.as_ref().unwrap();
    file.with_state(|s| s.clear_calls()).unwrap();
    let prepared = prepare_copy_packages(
        f.home.path(),
        &CopySource::Spot(&f.source),
        &f.target,
        &f.request(),
        false,
    )
    .unwrap();
    let downloads = file
        .with_state(|s| {
            s.recorded_calls()
                .iter()
                .filter(|call| {
                    call.op == "download_document"
                        && call.peer_id.as_ref() == Some(&f.source.peer.id)
                })
                .count()
        })
        .unwrap();
    // Two fresh verified META reads; no package or cover download.
    assert_eq!(downloads, 2);
    let outcome = copy_prepared_packages(prepared, &f.target, false, f.transport.as_ref()).unwrap();
    assert_eq!(outcome.copied.len(), 2);
    for entry in f.target.resolve_head_fresh(None).unwrap().snapshot.entries {
        let preview = f
            .target
            .load_package_cover_preview(&entry, true, 4096, 4096)
            .unwrap()
            .unwrap();
        assert_eq!((preview.width, preview.height), (32, 32));
        assert!(
            preview
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| *p == [29, 103, 191, 255])
        );
        f.target
            .fetch_package_default(&entry.group, &entry.name, &entry.version, None)
            .unwrap();
    }
}

#[test]
fn conflict_preflight_is_all_or_nothing_and_replace_uses_one_batch() {
    let f = Fixture::new(true);
    f.copy(&CopySource::Spot(&f.source), &f.request()).unwrap();
    let before = f.target.resolve_head_fresh(None).unwrap();
    std::fs::write(
        f.local
            .path()
            .join("org.demo/one/v1.0.0/vibevm/vibespecs/doc.md"),
        "new content",
    )
    .unwrap();
    let source = CopySource::Directory {
        label: "local",
        root: f.local.path(),
    };
    assert!(f.copy(&source, &f.request()).is_err());
    assert_eq!(
        f.target.resolve_head_fresh(None).unwrap().snapshot,
        before.snapshot
    );
    let mut request = f.request();
    request.replace = true;
    request.delete_old = true;
    let result = f.copy(&source, &request).unwrap();
    assert_eq!(result.copied.len(), 1);
    assert_eq!(result.skipped.len(), 1);
    assert_eq!(result.meta_generation, before.snapshot.generation + 1);
    assert!(!result.deleted_old_msg_ids.is_empty());
}

#[test]
fn partial_batch_returns_structured_failures_without_retrying() {
    use crate::spot::transport::{FaultKind, FaultRule};
    let f = Fixture::new(true);
    f.file
        .as_ref()
        .unwrap()
        .with_state(|state| {
            state.faults.push_back(FaultRule {
                user_id: Some("target-author".into()),
                op: "send_document".into(),
                kind: FaultKind::Disconnected,
            });
        })
        .unwrap();
    let result = f.copy(&CopySource::Spot(&f.source), &f.request()).unwrap();
    assert_eq!(result.failed.len(), 1);
    assert_eq!(result.copied.len(), 1);
    assert_eq!(
        f.target
            .resolve_head_fresh(None)
            .unwrap()
            .snapshot
            .entries
            .len(),
        1
    );
}
